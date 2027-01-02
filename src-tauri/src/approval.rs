//! "Windows asks only once": a scheduled task with administrator rights starts the sensor bridge.
//!
//! The app lives in a folder that every program of the user can change, so the task must never
//! start anything from there. What it starts is a copy under Program Files, which only an
//! administrator can change, through a small launcher (this program under another name) that
//! drops the user's environment: variables such as COR_PROFILER would load code into the helper.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use windows::core::{Interface, BSTR, HRESULT};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevationType, TokenElevationTypeLimited, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::util::{from_wide, wide};

/// One task per Windows user; the name ends with the user's id.
const TASK: &str = "PC Monitor Bridge ";
const FOLDER: &str = "PC Monitor Bridge";
const HELPER: &str = "PcmBridge.exe";
const LAUNCHER: &str = "PcmLauncher.exe";
const VERSION_FILE: &str = "launcher.txt";
/// Raise this when `start_copy` or the task's arguments change: the copy is then made again,
/// which needs the user's approval once more.
const LAUNCHER_VERSION: &str = "1";
/// The approval came from another account than the one that uses the app.
const OTHER_ACCOUNT: i32 = 3;
const SETUP_LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Approval {
    /// Windows never asks (the app runs as administrator) or always must (not an administrator).
    Unavailable,
    Off,
    On,
    /// The app was updated and the copy was not: the next start asks once.
    Stale,
}

/// What the helper needs to find its way back to the app.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub port: u16,
    pub token: String,
    pub parent: u32,
}

impl Call {
    /// The helper's own arguments.
    pub fn args(&self) -> String {
        format!("--connect {} --token {} --parent {}", self.port, self.token, self.parent)
    }

    fn line(&self) -> String {
        format!("{} {} {}", self.port, self.token, self.parent)
    }

    /// Any program can start the task, so nothing but these three values gets through.
    fn parse(words: &[String]) -> Option<Self> {
        let [port, token, parent] = words else { return None };
        let port = port.parse().ok().filter(|p| *p != 0)?;
        let hex = (1..=128).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_hexdigit());
        hex.then_some(Self { port, token: token.clone(), parent: parent.parse().ok()? })
    }
}

#[derive(Debug, PartialEq)]
enum Verb {
    Run(Call),
    Approve { sid: String, from: PathBuf },
    Forget,
}

/// None = an ordinary start of the app; Some(Err) = one of ours that makes no sense.
fn verb(args: &[String]) -> Option<Result<Verb, ()>> {
    let first = args.first()?;
    if !first.starts_with("--bridge-") {
        return None;
    }
    let found = match (first.as_str(), &args[1..]) {
        ("--bridge-run", rest) => Call::parse(rest).map(Verb::Run),
        ("--bridge-approve", [sid, from]) if is_sid(sid) => Some(Verb::Approve { sid: sid.clone(), from: from.into() }),
        ("--bridge-forget", []) => Some(Verb::Forget),
        _ => None,
    };
    Some(found.ok_or(()))
}

fn is_sid(s: &str) -> bool {
    s.starts_with("S-1-") && s.len() < 200 && s[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// This program is also the launcher and the installer of the copy. Some(code) = that was the
/// job and it is done: the app itself must not open.
pub fn handle_args() -> Option<i32> {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    Some(match verb(&args)? {
        Err(()) => 2,
        Ok(Verb::Run(call)) => start_copy(&call),
        Ok(Verb::Approve { sid, from }) => approve(&sid, &from).err().unwrap_or(0),
        Ok(Verb::Forget) => forget().err().map_or(0, |e| e.code().0),
    })
}

// ---------- in the app ----------

/// How things stand; `bridge` is the folder the app itself brings along.
pub fn state(bridge: &Path) -> Approval {
    let limited = needs_prompt();
    let task = limited && has_task();
    judge(limited, task, task && copy_dir().is_some_and(|to| fresh(bridge, &to)))
}

fn judge(limited: bool, task: bool, fresh: bool) -> Approval {
    match (limited, task, fresh) {
        (false, ..) => Approval::Unavailable,
        (_, false, _) => Approval::Off,
        (.., true) => Approval::On,
        _ => Approval::Stale,
    }
}

/// Asks Windows once and sets everything up (or takes it all back).
pub fn set(on: bool, bridge: &Path) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let args = if on {
        let sid = user_sid().ok_or("Windows kullanıcısı okunamadı")?;
        format!("--bridge-approve {sid} \"{}\"", bridge.display())
    } else {
        "--bridge-forget".into()
    };
    match crate::bridge::run_elevated(&me, &args, Some(SETUP_LIMIT))? {
        Some(0) => Ok(()),
        Some(OTHER_ACCOUNT) => Err("Onay başka bir yönetici hesabıyla verildi. Bu seçenek yalnızca kendi hesabınız yöneticiyse çalışır.".into()),
        Some(code) => Err(format!("Ayarlanamadı: {}", HRESULT(code).message())),
        None => Err("Ayarlanamadı: zaman aşımı".into()),
    }
}

/// Starts the helper through the task, without a prompt.
pub fn start(call: &Call) -> Result<(), String> {
    with_tasks(|root| unsafe {
        let task = root.GetTask(&BSTR::from(task_name().as_str()))?;
        task.Run(&VARIANT::from(call.line().as_str())).map(|_| ())
    })
    .map_err(|e| e.to_string())
}

// ---------- with administrator rights ----------

/// The task's job: starts the helper next to this program and stays until it ends.
fn start_copy(call: &Call) -> i32 {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return 1 };
    let started = std::process::Command::new(dir.join(HELPER))
        .args(call.args().split(' '))
        .env_clear()
        .envs(system_env())
        .current_dir(&dir)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn();
    match started.and_then(|mut child| child.wait()) {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => e.raw_os_error().unwrap_or(1),
    }
}

fn approve(sid: &str, from: &Path) -> Result<(), i32> {
    if user_sid().as_deref() != Some(sid) {
        return Err(OTHER_ACCOUNT);
    }
    let io = |e: std::io::Error| HRESULT::from_win32(e.raw_os_error().unwrap_or(1) as u32).0;
    let me = std::env::current_exe().map_err(io)?;
    let to = copy_dir().ok_or(2)?;
    if !fresh(from, &to) {
        install(from, &me, &to).map_err(io)?;
    }
    let xml = task_xml(&to.join(LAUNCHER), sid);
    register(&xml, TASK_CREATE_OR_UPDATE, &task_security(sid)).map_err(|e| e.code().0)
}

/// Takes the task away first: without it nothing starts the copy.
fn forget() -> windows::core::Result<()> {
    with_tasks(|root| unsafe {
        let all = root.GetTasks(TASK_ENUM_HIDDEN.0)?;
        let mut names = Vec::new();
        for i in 1..=all.Count()? {
            names.push(all.get_Item(&VARIANT::from(i))?.Name()?);
        }
        for name in names.iter().filter(|n| n.to_string().starts_with(TASK)) {
            root.DeleteTask(name, 0)?;
        }
        Ok(())
    })?;
    if let Some(dir) = copy_dir().filter(|d| d.exists()) {
        if std::fs::remove_dir_all(&dir).is_err() {
            // The helper is running from it; Windows deletes the rest at the next start.
            for path in files(&dir).into_iter().map(|f| dir.join(f)).chain([dir.clone()]) {
                unsafe { MoveFileExW(wide(&path.to_string_lossy()).as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
            }
        }
    }
    Ok(())
}

/// Makes the copy beside the old one first, so that a failure leaves the old one whole.
fn install(from: &Path, launcher: &Path, to: &Path) -> std::io::Result<()> {
    let staged = to.with_extension("new");
    let made = (|| {
        if staged.exists() {
            std::fs::remove_dir_all(&staged)?;
        }
        std::fs::create_dir_all(&staged)?;
        for name in files(from) {
            std::fs::copy(from.join(&name), staged.join(&name))?;
        }
        std::fs::copy(launcher, staged.join(LAUNCHER))?;
        std::fs::write(staged.join(VERSION_FILE), LAUNCHER_VERSION)?;
        if to.exists() {
            std::fs::remove_dir_all(to)?;
        }
        std::fs::rename(&staged, to)
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&staged);
    }
    made
}

// ---------- the copy ----------

fn copy_dir() -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath};
    let mut path = std::ptr::null_mut();
    unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut path) == 0;
        let dir = ok.then(|| PathBuf::from(read_wide(path)).join(FOLDER));
        windows_sys::Win32::System::Com::CoTaskMemFree(path as _);
        dir
    }
}

/// The names of the files in a folder; the helper has no folders inside.
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Whether the copy holds exactly the helper this app brings along.
fn fresh(from: &Path, to: &Path) -> bool {
    let ours = files(from);
    let theirs: Vec<String> = files(to).into_iter().filter(|n| n != LAUNCHER && n != VERSION_FILE).collect();
    let version = std::fs::read_to_string(to.join(VERSION_FILE)).unwrap_or_default();
    !ours.is_empty()
        && ours == theirs
        && version == LAUNCHER_VERSION
        && to.join(LAUNCHER).is_file()
        && ours.iter().all(|n| matches!((std::fs::read(from.join(n)), std::fs::read(to.join(n))), (Ok(a), Ok(b)) if a == b))
}

// ---------- the task ----------

fn task_name() -> String {
    format!("{TASK}{}", user_sid().unwrap_or_default())
}

fn task_xml(launcher: &Path, sid: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let dir = launcher.parent().unwrap_or(launcher);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts the PC Monitor sensor bridge without asking each time. Turn it off in PC Monitor: Settings.</Description></RegistrationInfo>
  <Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>--bridge-run $(Arg0)</Arguments><WorkingDirectory>{}</WorkingDirectory></Exec></Actions>
</Task>"#,
        esc(&launcher.to_string_lossy()),
        esc(&dir.to_string_lossy()),
    )
}

/// The user may read and start the task; only administrators may change it.
fn task_security(sid: &str) -> String {
    format!("O:BAG:BAD:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;GRGX;;;{sid})")
}

fn register(xml: &str, flags: TASK_CREATION, security: &str) -> windows::core::Result<()> {
    with_tasks(|root| unsafe {
        let none = VARIANT::default();
        let security = if security.is_empty() { VARIANT::default() } else { VARIANT::from(security) };
        root.RegisterTask(&BSTR::from(task_name().as_str()), &BSTR::from(xml), flags.0, &none, &none, TASK_LOGON_INTERACTIVE_TOKEN, &security).map(|_| ())
    })
}

/// Has Windows check a definition without registering it.
#[cfg(test)]
fn validate(xml: &str) -> windows::core::Result<()> {
    match register(xml, TASK_VALIDATE_ONLY, "") {
        // A valid definition comes back without a task.
        Err(e) if e.code().is_ok() => Ok(()),
        other => other,
    }
}

fn has_task() -> bool {
    with_tasks(|root| unsafe { root.GetTask(&BSTR::from(task_name().as_str())).map(|_| ()) }).is_ok()
}

fn with_tasks<T>(work: impl FnOnce(&ITaskFolder) -> windows::core::Result<T>) -> windows::core::Result<T> {
    unsafe {
        let entered = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let result = (|| {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            service.Connect(&none, &none, &none, &none)?;
            let root = service.GetFolder(&BSTR::from("\\"))?;
            debug_assert!(!root.as_raw().is_null());
            work(&root)
        })();
        if entered {
            CoUninitialize();
        }
        result
    }
}

// ---------- the user ----------

fn token_info(class: i32) -> Option<Vec<u64>> {
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        // Eight-byte units: the answer holds pointers.
        let mut buf = vec![0u64; 64];
        let mut size = 0;
        let ok = GetTokenInformation(token, class, buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut size) != 0;
        CloseHandle(token);
        ok.then_some(buf)
    }
}

/// An administrator whose programs run without administrator rights until Windows asks.
fn needs_prompt() -> bool {
    token_info(TokenElevationType).is_some_and(|b| b[0] as i32 == TokenElevationTypeLimited)
}

fn user_sid() -> Option<String> {
    let info = token_info(TokenUser)?;
    unsafe {
        let user = &*(info.as_ptr() as *const TOKEN_USER);
        let mut text = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
            return None;
        }
        let sid = read_wide(text);
        LocalFree(text as _);
        Some(sid)
    }
}

unsafe fn read_wide(p: *const u16) -> String {
    let len = (0..).take_while(|&i| *p.add(i) != 0).count();
    from_wide(std::slice::from_raw_parts(p, len))
}

/// The computer's own variables, with programs looked for in Windows' folders only.
fn system_env() -> Vec<(String, String)> {
    let mut env = Vec::new();
    unsafe {
        let mut block = std::ptr::null_mut();
        if CreateEnvironmentBlock(&mut block, std::ptr::null_mut(), 0) != 0 {
            let mut at = block as *const u16;
            while *at != 0 {
                let line = read_wide(at);
                at = at.add(line.encode_utf16().count() + 1);
                if let Some((name, value)) = line.split_once('=').filter(|(name, _)| !name.is_empty()) {
                    env.push((name.to_string(), value.to_string()));
                }
            }
            DestroyEnvironmentBlock(block);
        }
        let mut root = [0u16; 260];
        windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW(root.as_mut_ptr(), root.len() as u32);
        let root = from_wide(&root);
        env.retain(|(name, _)| !["path", "systemroot", "windir"].contains(&name.to_lowercase().as_str()));
        env.push(("PATH".into(), format!("{root}\\System32;{root};{root}\\System32\\Wbem;{root}\\System32\\WindowsPowerShell\\v1.0")));
        env.push(("SystemRoot".into(), root.clone()));
        env.push(("windir".into(), root));
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pcm-approval-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_call_survives_the_trip_through_the_task() {
        let call = Call { port: 50123, token: "0af9".repeat(16), parent: 4242 };
        let args = words(&format!("--bridge-run {}", call.line()));
        assert_eq!(verb(&args), Some(Ok(Verb::Run(call))));
    }

    #[test]
    fn the_task_takes_nothing_but_a_port_a_token_and_a_process() {
        for bad in ["", "0 ab 1", "70000 ab 1", "5000 xyz 1", "5000 ab -1", "5000 ab 1 --bridge-forget", "5000 ab", "5000  1"] {
            assert_eq!(verb(&words(&format!("--bridge-run {bad}"))), Some(Err(())), "{bad:?}");
        }
        assert_eq!(verb(&words(&format!("--bridge-run 5000 {} 1", "a".repeat(200)))), Some(Err(())));
    }

    #[test]
    fn an_unknown_bridge_verb_does_not_open_the_app() {
        assert_eq!(verb(&words("--bridge-other")), Some(Err(())));
        assert_eq!(verb(&words("--bridge-approve")), Some(Err(())));
        assert_eq!(verb(&words("--bridge-approve nobody C:\\x")), Some(Err(())));
        assert_eq!(verb(&words("--minimized")), None);
        assert_eq!(verb(&[]), None);
    }

    #[test]
    fn approving_carries_the_user_and_the_folder() {
        let args = vec!["--bridge-approve".to_string(), "S-1-5-21-1-2-3-1001".into(), "C:\\a b\\bridge".into()];
        assert_eq!(verb(&args), Some(Ok(Verb::Approve { sid: "S-1-5-21-1-2-3-1001".into(), from: "C:\\a b\\bridge".into() })));
        assert_eq!(verb(&words("--bridge-forget")), Some(Ok(Verb::Forget)));
    }

    #[test]
    fn the_task_definition_is_one_windows_accepts() {
        let xml = task_xml(Path::new("C:\\Program Files\\A & B\\PcmLauncher.exe"), "S-1-5-18");
        assert!(xml.contains("C:\\Program Files\\A &amp; B\\PcmLauncher.exe"));
        // The defaults stop a task after three days, on battery, and run it at low priority.
        for part in ["<ExecutionTimeLimit>PT0S<", "<DisallowStartIfOnBatteries>false<", "<StopIfGoingOnBatteries>false<", "<Priority>5<", "<RunLevel>HighestAvailable<"] {
            assert!(xml.contains(part), "{part}");
        }
        assert!(!xml.contains("<Triggers>"), "it runs only when the app asks");
        // Windows checks the definition; nothing is registered.
        validate(&task_xml(Path::new("C:\\Windows\\System32\\cmd.exe"), &user_sid().unwrap())).unwrap();
        assert!(validate("<Task/>").is_err());
    }

    #[test]
    fn only_administrators_may_change_the_task() {
        let s = task_security("S-1-5-21-1-2-3-1001");
        assert_eq!(s, "O:BAG:BAD:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;GRGX;;;S-1-5-21-1-2-3-1001)");
        use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW as read;
        let mut sd = std::ptr::null_mut();
        assert_ne!(unsafe { read(wide(&s).as_ptr(), 1, &mut sd, std::ptr::null_mut()) }, 0, "Windows cannot read it");
        unsafe { LocalFree(sd as _) };
    }

    #[test]
    fn the_copy_replaces_an_older_one_whole() {
        let dir = folder("copy");
        let (from, me, to) = (dir.join("bridge"), dir.join("app.exe"), dir.join("PC Monitor Bridge"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("PcmBridge.exe"), b"one").unwrap();
        std::fs::write(from.join("a.dll"), b"a").unwrap();
        std::fs::write(&me, b"launcher").unwrap();
        assert!(!fresh(&from, &to), "nothing there yet");

        install(&from, &me, &to).unwrap();
        assert!(fresh(&from, &to));
        assert_eq!(std::fs::read(to.join(LAUNCHER)).unwrap(), b"launcher");

        // A new version of the app: one file changed, one gone.
        std::fs::write(from.join("PcmBridge.exe"), b"two").unwrap();
        assert!(!fresh(&from, &to));
        std::fs::remove_file(from.join("a.dll")).unwrap();
        install(&from, &me, &to).unwrap();
        assert!(fresh(&from, &to));
        assert!(!to.join("a.dll").exists());

        // An extra file is not ours either.
        std::fs::write(to.join("extra.dll"), b"x").unwrap();
        assert!(!fresh(&from, &to));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "no leftovers");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_made_for_another_launcher_is_out_of_date() {
        let dir = folder("launcher");
        let (from, me, to) = (dir.join("bridge"), dir.join("app.exe"), dir.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("PcmBridge.exe"), b"one").unwrap();
        std::fs::write(&me, b"launcher").unwrap();
        install(&from, &me, &to).unwrap();
        // The app itself changes with every release; that alone asks for nothing.
        std::fs::write(&me, b"newer app").unwrap();
        assert!(fresh(&from, &to));
        std::fs::write(to.join(VERSION_FILE), "0").unwrap();
        assert!(!fresh(&from, &to));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_the_user_is_offered() {
        assert_eq!(judge(false, true, true), Approval::Unavailable);
        assert_eq!(judge(true, false, true), Approval::Off);
        assert_eq!(judge(true, true, true), Approval::On);
        assert_eq!(judge(true, true, false), Approval::Stale);
    }

    #[test]
    fn the_helper_gets_none_of_the_users_variables() {
        std::env::set_var("COR_PROFILER_PATH_PCM_TEST", "C:\\evil.dll");
        let env = system_env();
        let get = |name: &str| env.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone());
        assert!(get("COR_PROFILER_PATH_PCM_TEST").is_none());
        let root = get("SystemRoot").expect("programs need SystemRoot");
        assert!(Path::new(&root).join("System32").is_dir());
        for dir in get("PATH").unwrap().split(';') {
            assert!(dir.to_lowercase().starts_with(&root.to_lowercase()), "{dir}");
        }
    }
}
