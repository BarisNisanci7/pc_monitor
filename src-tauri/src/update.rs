//! Update check: asks GitHub for the latest published release and reports it when it is newer
//! than this build. Nothing is downloaded until the user asks for it; then the installer is
//! fetched from that release, checked against the SHA-256 GitHub published for it and run.
//! Uses the curl.exe that ships with Windows 10 1803+ / 11, so no HTTP / TLS crates are needed.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const REPO: &str = "BarisNisanci7/pc_monitor";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub url: String,
    pub notes: String,
    /// Size of the installer when it can be installed from here; None = only the page.
    pub install_mb: Option<f32>,
}

#[derive(Deserialize, Clone, Debug)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    /// "sha256:<hex>", worked out by GitHub at upload.
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// The installer of a release, once everything about it checks out.
#[derive(Clone, Debug, PartialEq)]
struct Installer {
    url: String,
    size: u64,
    sha256: String,
}

/// Name the installer is saved under; its process is looked up by it.
const SETUP_EXE: &str = "pc-monitor-setup.exe";
/// Far above the real size (about 5 MB); stops a runaway download.
const MAX_INSTALLER: u64 = 200 * 1024 * 1024;

fn installer(assets: &[Asset]) -> Option<Installer> {
    let a = assets.iter().find(|a| a.name.ends_with("_x64-setup.exe"))?;
    let sha256 = a.digest.as_deref()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let good_hash = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    let from_here = is_release_url(&a.browser_download_url) && a.browser_download_url.starts_with(&format!("https://github.com/{REPO}/releases/download/"));
    (good_hash && from_here && a.size > 0 && a.size <= MAX_INSTALLER).then(|| Installer { url: a.browser_download_url.clone(), size: a.size, sha256 })
}

/// "v0.1.2" / "0.1.2" -> [0, 1, 2]; anything after a '-' or '+' is ignored.
pub fn parse_version(s: &str) -> Option<Vec<u64>> {
    let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let parts: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty())
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// Only pages of this repository's releases may be opened from the update banner.
pub fn is_release_url(url: &str) -> bool {
    let prefix = format!("https://github.com/{REPO}/releases/");
    url.starts_with(&prefix) && !url.contains(char::is_whitespace) && !url.contains('"')
}

pub(crate) fn system32(exe: &str) -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join(exe)
}

pub fn check() -> Result<Option<UpdateInfo>, String> {
    Ok(latest()?.map(|(info, _)| info))
}

/// The newest release, if it is newer than this build, and its installer.
fn latest() -> Result<Option<(UpdateInfo, Option<Installer>)>, String> {
    let out = Command::new(system32("curl.exe"))
        .args([
            "-sS",
            "-L",
            "--max-time",
            "10",
            "-H",
            "Accept: application/vnd.github+json",
            "-A",
            "pc-monitor-update-check",
            &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl çalıştırılamadı: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let rel: Release = serde_json::from_slice(&out.stdout).map_err(|_| "GitHub yanıtı okunamadı".to_string())?;
    let current = env!("CARGO_PKG_VERSION");
    if rel.draft || rel.prerelease || !is_newer(&rel.tag_name, current) || !is_release_url(&rel.html_url) {
        return Ok(None);
    }
    let notes: String = rel.body.unwrap_or_default().chars().take(1500).collect();
    let setup = installer(&rel.assets).filter(|_| installed_dir().is_some());
    let info = UpdateInfo {
        version: rel.tag_name.trim_start_matches(['v', 'V']).to_string(),
        current: current.to_string(),
        url: rel.html_url,
        notes,
        install_mb: setup.as_ref().map(|s| s.size as f32 / 1_048_576.0),
    };
    Ok(Some((info, setup)))
}

/// Folder of the installed app; None when run from a build folder.
fn installed_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join("uninstall.exe").is_file().then_some(dir)
}

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("updates")
}

fn pending_path(data_dir: &Path) -> PathBuf {
    data_dir.join("update-pending.json")
}

/// A checked installer. The open handle keeps other programs from changing the file between
/// the check and the start.
pub struct Ready {
    pub version: String,
    path: PathBuf,
    _lock: File,
}

/// Opens `path` so that others can only read it, and compares it with what GitHub published.
fn verify(path: &Path, want: &Installer) -> Result<File, String> {
    const FILE_SHARE_READ: u32 = 1;
    let mut f = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).map_err(|e| format!("İndirilen dosya açılamadı: {e}"))?;
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hash.update(&buf[..n]);
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if size != want.size || got != want.sha256 {
        return Err("İndirilen dosya GitHub'daki dosyayla eşleşmiyor; kurulmadı".into());
    }
    Ok(f)
}

/// Downloads and checks the installer of the newest release. `progress` gets 0..=100.
pub fn download(data_dir: &Path, progress: &dyn Fn(u8)) -> Result<Ready, String> {
    let Some((info, setup)) = latest()? else { return Err("Güncel sürümü kullanıyorsun".into()) };
    let setup = setup.ok_or("Bu sürüm uygulama içinden kurulamıyor; indirme sayfasını kullanın")?;
    let dir = dir(data_dir);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(SETUP_EXE);
    fetch(&setup, &path, progress)?;
    let lock = verify(&path, &setup).inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    progress(100);
    Ok(Ready { version: info.version, path, _lock: lock })
}

fn fetch(setup: &Installer, path: &Path, progress: &dyn Fn(u8)) -> Result<(), String> {
    let mut child = Command::new(system32("curl.exe"))
        .args(["-sS", "-L", "--fail", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--max-time", "900", "-A", "pc-monitor-update-check"])
        .args(["--max-filesize", &MAX_INSTALLER.to_string(), "-o"])
        .arg(path)
        .arg(&setup.url)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl çalıştırılamadı: {e}"))?;
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        let have = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        progress((have * 99 / setup.size).min(99) as u8);
        std::thread::sleep(Duration::from_millis(200));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("İndirilemedi: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

/// What cmd.exe runs: the silent installer (/UPDATE: no new shortcuts), then the app again
/// with this process's rights (the installer's own restart would drop administrator ones).
fn install_command(setup: &Path, app: &Path) -> Result<String, String> {
    let (setup, app) = (setup.to_string_lossy(), app.to_string_lossy());
    // Inside quotes only these two still mean something to cmd.exe.
    if [&setup, &app].iter().any(|p| p.contains(['%', '"'])) {
        return Err("Kurulum klasörünün adı desteklenmiyor; indirme sayfasını kullanın".into());
    }
    Ok(format!("/D /S /C \"start \"\" /wait \"{setup}\" /S /UPDATE & start \"\" \"{app}\"\""))
}

/// Starts the installer. The caller has stopped the helper and must exit right after.
pub fn install(ready: &Ready, data_dir: &Path) -> Result<(), String> {
    let app = std::env::current_exe().map_err(|e| e.to_string())?;
    let args = install_command(&ready.path, &app)?;
    crate::util::save_json(&pending_path(data_dir), &ready.version)?;
    Command::new(system32("cmd.exe"))
        .raw_arg(args)
        .current_dir(system32(""))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(pending_path(data_dir));
            format!("Kurulum başlatılamadı: {e}")
        })?;
    // The file stays locked until Windows has it open to run it.
    if !crate::util::wait_until(Duration::from_secs(30), || crate::util::process_running(SETUP_EXE)) {
        let _ = fs::remove_file(pending_path(data_dir));
        return Err("Kurulum başlatılamadı: Windows kurulum dosyasını açmadı".into());
    }
    Ok(())
}

/// How the update that restarted the app went.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Outcome {
    pub version: String,
    pub ok: bool,
}

static OUTCOME: Mutex<Option<Outcome>> = Mutex::new(None);

/// At start-up: notes how the last update went and removes the downloaded installer.
pub fn settle(data_dir: &Path) {
    let _ = fs::remove_dir_all(dir(data_dir));
    let path = pending_path(data_dir);
    let Some(version) = crate::util::load_json::<String>(&path) else { return };
    let _ = fs::remove_file(path);
    let ok = !is_newer(&version, env!("CARGO_PKG_VERSION"));
    if !ok {
        crate::errlog::error(format!("güncelleme kurulamadı: {version}"));
    }
    *OUTCOME.lock().unwrap() = Some(Outcome { version, ok });
}

/// Once: the window shows it as a message.
pub fn take_outcome() -> Option<Outcome> {
    OUTCOME.lock().unwrap().take()
}

pub fn open_release_page(url: &str) -> Result<(), String> {
    if !is_release_url(url) {
        return Err("Geçersiz adres".into());
    }
    // explorer.exe hands the URL to the default browser, in the user's own (non-elevated) session.
    Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// ---------- the watch ----------

const FIRST_CHECK: Duration = Duration::from_secs(8);
/// The app lives in the tray for days.
const RECHECK: Duration = Duration::from_secs(12 * 3600);

/// How the last check went.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Checked {
    #[default]
    None,
    UpToDate,
    Found,
    Error,
}

/// What the window shows of it.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub info: Option<UpdateInfo>,
    pub checking: bool,
    pub last_result: Checked,
    pub error: Option<String>,
    /// Put aside until the next start, or a newer version.
    pub dismissed: bool,
    /// Percent downloaded while a new version is being installed.
    pub installing: Option<u8>,
}

#[derive(Default)]
pub struct Updates(pub Mutex<Watch>);

/// Looks for a new version now and then, window or not.
#[derive(Default)]
pub struct Watch {
    pub view: View,
    next: Option<Instant>,
}

impl Watch {
    pub fn due(&mut self, now: Instant, enabled: bool) -> bool {
        if !enabled {
            self.next = None;
            return false;
        }
        let due = now >= *self.next.get_or_insert(now + FIRST_CHECK);
        if due {
            self.next = Some(now + RECHECK);
        }
        due
    }

    /// False when a check is running already.
    pub fn begin(&mut self) -> bool {
        self.view.error = None;
        !std::mem::replace(&mut self.view.checking, true)
    }

    pub fn done(&mut self, found: Result<Option<UpdateInfo>, String>) {
        let v = &mut self.view;
        v.checking = false;
        match found {
            Ok(info) => {
                v.last_result = if info.is_some() { Checked::Found } else { Checked::UpToDate };
                let version = |i: &Option<UpdateInfo>| i.as_ref().map(|i| i.version.clone());
                v.dismissed &= version(&info) == version(&v.info);
                v.info = info;
            }
            Err(e) => {
                v.last_result = Checked::Error;
                v.error = Some(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(version: &str) -> UpdateInfo {
        UpdateInfo { version: version.into(), current: "0.4.0".into(), url: String::new(), notes: String::new(), install_mb: None }
    }

    #[test]
    fn a_new_version_is_looked_for_soon_after_the_start_and_twice_a_day() {
        let t = Instant::now();
        let mut w = Watch::default();
        assert!(!w.due(t, true) && !w.due(t + FIRST_CHECK / 2, true));
        assert!(w.due(t + FIRST_CHECK, true));
        assert!(!w.due(t + FIRST_CHECK * 2, true));
        let next = t + FIRST_CHECK + RECHECK;
        assert!(w.due(next, true));
        // Switched off, and on again.
        assert!(!w.due(next + RECHECK * 2, false));
        assert!(!w.due(next + RECHECK * 3, true));
        assert!(w.due(next + RECHECK * 3 + FIRST_CHECK, true));
    }

    #[test]
    fn what_was_found_is_kept_for_the_window() {
        let mut w = Watch::default();
        assert!(w.begin() && w.view.checking);
        assert!(!w.begin(), "one at a time");
        w.done(Ok(Some(found("0.5.0"))));
        assert_eq!((w.view.last_result, w.view.checking), (Checked::Found, false));
        w.view.dismissed = true;
        w.begin();
        w.done(Err("no network".into()));
        assert_eq!((w.view.last_result, w.view.error.as_deref()), (Checked::Error, Some("no network")));
        assert!(w.view.info.is_some() && w.view.dismissed, "still the last thing known");
        w.begin();
        assert_eq!(w.view.error, None);
        w.done(Ok(Some(found("0.5.0"))));
        assert!(w.view.dismissed);
        w.done(Ok(Some(found("0.6.0"))));
        assert!(!w.view.dismissed, "a newer one is news");
        w.done(Ok(None));
        assert_eq!((w.view.last_result, w.view.info.is_none()), (Checked::UpToDate, true));
    }

    #[test]
    fn version_compare() {
        assert!(is_newer("v0.1.2", "0.1.1"));
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.1.1.0", "0.1.1"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("v0.1.2-beta", "0.1.2"));
        assert!(!is_newer("abc", "0.1.1"));
    }

    /// Network: `cargo test live_check -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_check() {
        let rel = check();
        println!("{rel:?}");
        assert!(rel.is_ok());
    }

    fn asset(name: &str, url: &str, digest: Option<&str>) -> Asset {
        Asset { name: name.into(), size: 5_000_000, browser_download_url: url.into(), digest: digest.map(Into::into) }
    }

    #[test]
    fn installer_must_be_ours_and_have_a_checksum() {
        let url = "https://github.com/BarisNisanci7/pc_monitor/releases/download/v1.0.0/PC.Monitor_1.0.0_x64-setup.exe";
        let name = "PC.Monitor_1.0.0_x64-setup.exe";
        let hash = format!("sha256:{}", "A1".repeat(32));
        assert_eq!(installer(&[asset("notes.txt", url, None), asset(name, url, Some(&hash))]).unwrap().sha256, "a1".repeat(32));
        assert!(installer(&[asset(name, url, None)]).is_none());
        assert!(installer(&[asset(name, url, Some("sha256:12"))]).is_none());
        assert!(installer(&[asset(name, "https://github.com/other/repo/releases/download/v1/x_x64-setup.exe", Some(&hash))]).is_none());
        assert!(installer(&[]).is_none());
    }

    #[test]
    fn a_changed_file_is_refused_and_a_checked_one_is_locked_but_runs() {
        let dir = std::env::temp_dir().join(format!("pcm test update {}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // A harmless system program stands in for the installer.
        let path = dir.join("setup.exe");
        let bytes = fs::read(system32("where.exe")).unwrap();
        fs::write(&path, &bytes).unwrap();
        let sha256: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let want = Installer { url: String::new(), size: bytes.len() as u64, sha256 };
        assert!(verify(&path, &Installer { sha256: "0".repeat(64), ..want.clone() }).is_err());
        assert!(verify(&path, &Installer { size: 1, ..want.clone() }).is_err());
        let lock = verify(&path, &want).unwrap();
        assert!(fs::write(&path, b"x").is_err() && fs::remove_file(&path).is_err(), "nobody can swap it");
        // The same command line as a real update: "installer" first, then "the app".
        let app = dir.join("the app.cmd");
        fs::write(&app, "@echo started> \"%~dp0ran.txt\"\r\n@exit\r\n").unwrap();
        let args = install_command(&path, &app).unwrap();
        Command::new(system32("cmd.exe")).raw_arg(args).current_dir(system32("")).creation_flags(CREATE_NO_WINDOW).status().unwrap();
        for _ in 0..50 {
            if dir.join("ran.txt").exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(dir.join("ran.txt").exists());
        drop(lock);
        std::thread::sleep(Duration::from_millis(300));
        let _ = fs::remove_dir_all(&dir);
        assert!(install_command(Path::new("C:\\a%b\\s.exe"), &app).is_err());
    }

    /// Network: downloads and checks the installer of the newest release, runs nothing.
    /// `cargo test live_download -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_download() {
        let out = Command::new(system32("curl.exe")).args(["-sS", "-L", &format!("https://api.github.com/repos/{REPO}/releases/latest")]).output().unwrap();
        let rel: Release = serde_json::from_slice(&out.stdout).unwrap();
        let setup = installer(&rel.assets).expect("installer with checksum");
        let path = std::env::temp_dir().join(format!("pcm-live-{}.exe", std::process::id()));
        fetch(&setup, &path, &|p| println!("{p}%")).unwrap();
        verify(&path, &setup).unwrap();
        println!("{} ok", setup.url);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn release_url_guard() {
        assert!(is_release_url("https://github.com/BarisNisanci7/pc_monitor/releases/tag/v0.1.1"));
        assert!(!is_release_url("https://github.com/other/repo/releases/tag/v1"));
        assert!(!is_release_url("https://github.com/BarisNisanci7/pc_monitor/releases/ x"));
        assert!(!is_release_url("file:///C:/Windows/System32/calc.exe"));
    }
}
