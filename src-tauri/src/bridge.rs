//! Client for PcmBridge.exe — the (optionally elevated) helper that hosts
//! LibreHardwareMonitor sensors, fan control and the ETW frame-time listener.
//!
//! The app listens on a loopback port and the helper connects back with a one-time
//! token, then answers line-based commands with one JSON line each.

use crate::approval::{self, Approval, Call};
use crate::util::wide;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Sensor {
    pub id: String,
    pub hardware: String,
    pub hardware_type: String,
    pub name: String,
    pub kind: String,
    pub value: Option<f32>,
    pub min: Option<f32>,
    pub max: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct FanControl {
    pub id: String,
    pub hardware: String,
    pub name: String,
    pub percent: Option<f32>,
    pub rpm: Option<f32>,
    pub mode: String,
    pub backend: String,
    /// Tach sensor that belongs to this control (so it is not listed twice).
    #[serde(default)]
    pub fan_sensor_id: Option<String>,
    /// The user's own name for it.
    #[serde(default)]
    pub label: Option<String>,
}

impl FanControl {
    pub fn shown_name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }

    /// Going by the board's name or by the user's.
    pub fn is_pump(&self) -> bool {
        crate::guard::is_pump(&self.name) || self.label.as_deref().is_some_and(crate::guard::is_pump)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RgbState {
    pub supported: bool,
    #[serde(default)]
    pub kind: String,
    /// Controller name reported by the device (RGB Fusion 2, Mystic Light), if any.
    #[serde(default)]
    pub product: Option<String>,
    #[serde(default)]
    pub max_brightness: u8,
    #[serde(default)]
    pub r: u8,
    #[serde(default)]
    pub g: u8,
    #[serde(default)]
    pub b: u8,
    #[serde(default)]
    pub brightness: u8,
    #[serde(default)]
    pub rainbow: bool,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct FpsEntry {
    pub pid: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub fps: f32,
    #[serde(default)]
    pub frames: Vec<f32>,
}

/// One remote endpoint of a process that had traffic within the last minute.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct NetConn {
    pub addr: String,
    /// The name it was looked up by, when Windows' DNS client saw the lookup.
    pub host: Option<String>,
    pub port: u16,
    /// "tcp" | "udp"
    pub proto: String,
    /// False for an address on the local network.
    pub public: bool,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_total: u64,
    pub tx_total: u64,
}

/// One process's network traffic from the bridge's ETW listener.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetApp {
    pub pid: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub rx_bps: f64,
    #[serde(default)]
    pub tx_bps: f64,
    #[serde(default)]
    pub rx_total: u64,
    #[serde(default)]
    pub tx_total: u64,
    #[serde(default)]
    pub connections: u32,
    /// Busiest remote address lately (an internet one when there is any).
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub remote_host: Option<String>,
    #[serde(default)]
    pub remote_port: u16,
    /// "tcp" | "udp"
    #[serde(default)]
    pub proto: Option<String>,
    /// The endpoints with the most data; `conns_total` also counts those left out.
    #[serde(default)]
    pub conns: Vec<NetConn>,
    #[serde(default)]
    pub conns_total: u32,
}

/// Where the bridge is with the per-app network rules (QoS / firewall).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetRulesStatus {
    #[serde(default)]
    pub busy: bool,
    #[serde(default)]
    pub applied: u32,
    #[serde(default)]
    pub error: Option<String>,
}

/// Per-app traffic plus rule status, as the Network page shows them.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetView {
    pub running: bool,
    pub elevated: bool,
    pub available: bool,
    pub error: Option<String>,
    pub apps: Vec<NetApp>,
    pub rules: Option<NetRulesStatus>,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Poll {
    #[serde(default)]
    pub net_apps: Vec<NetApp>,
    #[serde(default)]
    pub net_available: bool,
    #[serde(default)]
    pub net_error: Option<String>,
    #[serde(default)]
    pub net_rules: Option<NetRulesStatus>,
    #[serde(default)]
    pub sensors: Vec<Sensor>,
    #[serde(default)]
    pub controls: Vec<FanControl>,
    #[serde(default)]
    pub fps: Vec<FpsEntry>,
    #[serde(default)]
    pub fps_available: bool,
    #[serde(default)]
    pub ec_backend: Option<String>,
    #[serde(default)]
    pub ec_enabled: bool,
    #[serde(default)]
    pub rgb: Option<RgbState>,
    #[serde(default)]
    pub fan_boost: Option<bool>,
    #[serde(default)]
    pub cpu_limits: Option<CpuLimits>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BridgeState {
    pub status: String,
    pub elevated: bool,
    pub message: Option<String>,
    pub sensors: Vec<Sensor>,
    pub controls: Vec<FanControl>,
    pub fps_available: bool,
    pub ec_backend: Option<String>,
    pub ec_enabled: bool,
    pub rgb: Option<RgbState>,
    pub fan_boost: Option<bool>,
    pub cpu_limits: Option<CpuLimits>,
    /// Most our presets and curves may run a fan at right now (quiet hours), %.
    pub fan_limit: Option<f32>,
}

/// What every page shows of the bridge; the sensors stay behind.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BridgeSummary {
    pub status: String,
    pub elevated: bool,
    /// Why it is not working.
    pub message: Option<String>,
}

/// The helper is part of the installation, so installing again brings it back.
pub const MISSING: &str = "Sensör köprüsü bulunamadı (PcmBridge.exe). Uygulamayı yeniden kurun.";

/// One Precision Boost limit from the AMD SMU PM table: configured limit and live value.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct LimitPair {
    #[serde(default)]
    pub limit: f32,
    #[serde(default)]
    pub value: f32,
}

/// CPU power limits, read-only. AMD: PPT (W), TDC / EDC (A) from the SMU PM table.
/// Intel: PL1 / PL2 (W, value = package power) from RAPL MSRs. Both: thermal limit (°C).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CpuLimits {
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub table_version: Option<String>,
    #[serde(default)]
    pub ppt: Option<LimitPair>,
    #[serde(default)]
    pub tdc: Option<LimitPair>,
    #[serde(default)]
    pub edc: Option<LimitPair>,
    #[serde(default)]
    pub thm: Option<LimitPair>,
    #[serde(default)]
    pub pl1: Option<LimitPair>,
    #[serde(default)]
    pub pl2: Option<LimitPair>,
    #[serde(default)]
    pub pl1_window_s: Option<f32>,
    #[serde(default)]
    pub pl1_enabled: Option<bool>,
    #[serde(default)]
    pub pl2_enabled: Option<bool>,
    #[serde(default)]
    pub locked: Option<bool>,
    /// What currently holds the CPU back (Intel): "pl1", "pl2", "thermal", "prochot".
    #[serde(default)]
    pub reasons: Vec<String>,
    /// Intel: the two copies of the limits (the CPU enforces the lower one).
    #[serde(default)]
    pub msr: Option<LimitCopy>,
    #[serde(default)]
    pub mmio: Option<LimitCopy>,
    /// Intel: package power held flat under full load below every known limit (W).
    #[serde(default)]
    pub observed_cap_w: Option<f32>,
    /// Intel laptops (Uniwill): CPU power limits held by the EC / OEM power mode.
    #[serde(default)]
    pub ec: Option<EcPowerLimits>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct EcPowerLimits {
    #[serde(default)]
    pub pl1: Option<f32>,
    #[serde(default)]
    pub pl2: Option<f32>,
    #[serde(default)]
    pub pl4: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct LimitCopy {
    #[serde(default)]
    pub pl1: f32,
    #[serde(default)]
    pub pl2: f32,
    #[serde(default)]
    pub pl1_enabled: bool,
    #[serde(default)]
    pub pl2_enabled: bool,
}

struct Conn {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Conn {
    /// Takes an accepted connection and reads the line the helper introduces itself with.
    fn open(stream: TcpStream, first: Duration, later: Duration) -> std::io::Result<(Self, String)> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(first))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream.set_nodelay(true)?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        stream.set_read_timeout(Some(later))?;
        Ok((Self { reader, writer: stream }, line))
    }

    /// Sends one command and waits for its one-line answer.
    fn ask(&mut self, cmd: &str) -> std::io::Result<String> {
        self.writer.write_all(cmd.as_bytes())?;
        self.writer.write_all(b"\n")?;
        self.writer.flush()?;
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "closed"));
        }
        Ok(line)
    }
}

/// A helper that has said hello.
struct Connected {
    conn: Conn,
    light: Option<Conn>,
    elevated: bool,
    child: Option<std::process::Child>,
}

struct Inner {
    status: String,
    elevated: bool,
    message: Option<String>,
    conn: Option<Conn>,
    last: Poll,
    child: Option<std::process::Child>,
    generation: u64,
    /// Network rule lines the current connection last accepted (None = nothing sent yet).
    rules_sent: Option<String>,
    /// Why the bridge refused the last rule set, if it did.
    rules_error: Option<String>,
    /// Fans that follow a preset or a curve of ours; the helper itself cannot tell.
    on_curve: Vec<String>,
    fan_limit: Option<f32>,
    fan_names: std::collections::HashMap<String, String>,
}

/// A processor temperature of 0 means that the driver could not read it.
pub(crate) fn drop_unread(sensors: &mut [Sensor]) {
    for s in sensors.iter_mut().filter(|s| s.hardware_type == "Cpu" && s.kind == "Temperature" && s.value.is_some_and(|v| v <= 0.0)) {
        s.value = None;
    }
}

fn mark_modes(controls: &mut [FanControl], on_curve: &[String]) {
    for c in controls.iter_mut().filter(|c| on_curve.contains(&c.id)) {
        c.mode = "curve".into();
    }
}

#[derive(Clone)]
pub struct Bridge {
    inner: Arc<Mutex<Inner>>,
    /// A second connection that carries only lighting, so a colour fade does not wait for the
    /// sensor reads. The helper opens it when the lights are a USB device of their own.
    light: Arc<Mutex<Option<Conn>>>,
}

/// Standard base64 with padding (bridge commands are space-separated words).
pub fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn random_token() -> String {
    let mut out = String::new();
    for _ in 0..4 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(std::process::id() as u64);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Starts a program as administrator, after Windows has asked. With `wait` it returns the
/// program's exit code, or None when it did not end in time.
pub fn run_elevated(exe: &Path, args: &str, wait: Option<Duration>) -> Result<Option<i32>, String> {
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(args);
    let dir = wide(&exe.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.lpDirectory = dir.as_ptr();
        info.nShow = 0; // SW_HIDE
        if wait.is_some() {
            info.fMask = SEE_MASK_NOCLOSEPROCESS;
        }
        if ShellExecuteExW(&mut info) == 0 {
            let err = std::io::Error::last_os_error();
            return Err(if err.raw_os_error() == Some(1223) {
                "Yönetici izni (UAC) reddedildi".into()
            } else {
                format!("Sensör köprüsü başlatılamadı: {err}")
            });
        }
        let Some(limit) = wait.filter(|_| !info.hProcess.is_null()) else { return Ok(None) };
        let mut code = 0;
        let ended = WaitForSingleObject(info.hProcess, limit.as_millis() as u32) == 0 && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        Ok(ended.then_some(code as i32))
    }
}

/// Starts the helper without a prompt where the user has approved that; false = Windows must ask.
/// After an update of the app the approved copy is renewed first, which asks once.
fn approved_start(exe: &Path, call: &Call) -> Result<bool, String> {
    let Some(dir) = exe.parent() else { return Ok(false) };
    match approval::state(dir) {
        Approval::On => {}
        Approval::Stale => approval::set(true, dir)?,
        Approval::Off | Approval::Unavailable => return Ok(false),
    }
    Ok(approval::start(call).is_ok())
}

impl Bridge {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                status: "stopped".into(),
                elevated: false,
                message: None,
                conn: None,
                last: Poll::default(),
                child: None,
                generation: 0,
                rules_sent: None,
                rules_error: None,
                on_curve: Vec::new(),
                fan_limit: None,
                fan_names: Default::default(),
            })),
            light: Arc::default(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.inner.lock().unwrap().conn.is_some()
    }

    /// Why the bridge is not working, while it is in the error state.
    pub fn failure(&self) -> Option<String> {
        let g = self.inner.lock().unwrap();
        (g.status == "error").then(|| g.message.clone().unwrap_or_else(|| "?".into()))
    }

    pub fn summary(&self) -> BridgeSummary {
        let g = self.inner.lock().unwrap();
        BridgeSummary { status: g.status.clone(), elevated: g.elevated, message: g.message.clone() }
    }

    pub fn state(&self) -> BridgeState {
        let g = self.inner.lock().unwrap();
        BridgeState {
            status: g.status.clone(),
            elevated: g.elevated,
            message: g.message.clone().or_else(|| g.last.message.clone()),
            sensors: g.last.sensors.clone(),
            controls: g.last.controls.clone(),
            fps_available: g.last.fps_available,
            ec_backend: g.last.ec_backend.clone(),
            ec_enabled: g.last.ec_enabled,
            rgb: g.last.rgb.clone(),
            fan_boost: g.last.fan_boost,
            cpu_limits: g.last.cpu_limits.clone(),
            fan_limit: g.fan_limit,
        }
    }

    pub fn start(&self, exe: Option<PathBuf>, elevated: bool, ec_enabled: bool) -> Result<(), String> {
        let generation;
        {
            let mut g = self.inner.lock().unwrap();
            if g.status == "starting" || g.conn.is_some() {
                return Ok(());
            }
            let Some(_) = exe.as_ref().filter(|p| p.is_file()) else {
                g.status = "missing".into();
                g.message = Some(MISSING.into());
                return Err(g.message.clone().unwrap());
            };
            g.status = "starting".into();
            g.message = None;
            g.generation += 1;
            generation = g.generation;
        }
        let exe = exe.unwrap();
        let this = self.clone();
        std::thread::spawn(move || {
            let result = this.connect(&exe, elevated, generation);
            let mut g = this.inner.lock().unwrap();
            if g.generation != generation {
                return;
            }
            match result {
                Ok(up) => {
                    g.conn = Some(up.conn);
                    *this.light.lock().unwrap() = up.light;
                    g.rules_sent = None;
                    g.child = up.child;
                    g.elevated = up.elevated;
                    g.status = "running".into();
                    g.message = None;
                    drop(g);
                    if ec_enabled {
                        let _ = this.command("ec on");
                    }
                }
                Err(e) => {
                    g.status = "error".into();
                    g.message = Some(e);
                }
            }
        });
        Ok(())
    }

    fn connect(
        &self,
        exe: &PathBuf,
        elevated: bool,
        generation: u64,
    ) -> Result<Connected, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = random_token();
        let call = Call { port, token: token.clone(), parent: std::process::id() };
        let mut child = None;
        // Started by the approved task: when nobody comes, Windows has to be asked after all.
        let mut ask_at = None;
        if elevated {
            if approved_start(exe, &call)? {
                ask_at = Some(Instant::now() + Duration::from_secs(20));
            } else {
                run_elevated(exe, &call.args(), None)?;
            }
        } else {
            child = Some(
                std::process::Command::new(exe)
                    .args(call.args().split(' '))
                    .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                    .spawn()
                    .map_err(|e| format!("Sensör köprüsü başlatılamadı: {e}"))?,
            );
        }
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let mut deadline = Instant::now() + Duration::from_secs(45);
        loop {
            if self.inner.lock().unwrap().generation != generation {
                return Err("İptal edildi".into());
            }
            if ask_at.is_some_and(|at| Instant::now() > at) {
                ask_at = None;
                run_elevated(exe, &call.args(), None)?;
                deadline = Instant::now() + Duration::from_secs(45);
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    // The helper says hello after opening the hardware, which may take a while
                    // under load; commands after that get a short timeout.
                    let left = deadline.saturating_duration_since(Instant::now()).max(Duration::from_secs(20));
                    let Ok((conn, line)) = Conn::open(stream, left, Duration::from_secs(8)) else {
                        continue;
                    };
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 3 && parts[0] == "hello" && parts[1] == token {
                        let light = if parts.get(3) == Some(&"light") { Self::light_line(&listener, &token) } else { None };
                        return Ok(Connected { conn, light, elevated: parts[2] == "1", child });
                    }
                    // Wrong token: not our helper, keep waiting.
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return Err("Sensör köprüsü yanıt vermedi (zaman aşımı)".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// The helper's lighting connection, which it opened before saying hello.
    fn light_line(listener: &TcpListener, token: &str) -> Option<Conn> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((stream, _)) => match Conn::open(stream, Duration::from_secs(2), Duration::from_secs(3)) {
                    Ok((conn, line)) if line.split_whitespace().eq(["light", token]) => return Some(conn),
                    _ => {}
                },
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        None
    }

    fn roundtrip(g: &mut Inner, cmd: &str) -> Result<String, String> {
        let conn = g.conn.as_mut().ok_or("Sensör köprüsü çalışmıyor")?;
        match conn.ask(cmd) {
            Ok(line) => Ok(line),
            Err(e) => {
                g.conn = None;
                g.rules_sent = None;
                g.child = None;
                g.status = "error".into();
                g.message = Some(format!("Sensör köprüsü bağlantısı koptu: {e}"));
                g.last = Poll::default();
                Err(g.message.clone().unwrap())
            }
        }
    }

    /// Sends a command that answers `{"ok":bool,"error":string?}`.
    pub fn command(&self, cmd: &str) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        let line = Self::roundtrip(&mut g, cmd)?;
        Self::outcome(&line)
    }

    /// Whether lighting commands have a connection of their own.
    pub fn has_light_line(&self) -> bool {
        self.light.lock().unwrap().is_some()
    }

    /// Sends a lighting command: on its own connection when there is one, else like the others.
    pub fn light(&self, cmd: &str) -> Result<(), String> {
        {
            let mut line = self.light.lock().unwrap();
            if let Some(conn) = line.as_mut() {
                match conn.ask(cmd) {
                    Ok(answer) => return Self::outcome(&answer),
                    Err(_) => *line = None,
                }
            }
        }
        self.command(cmd)
    }

    fn outcome(line: &str) -> Result<(), String> {
        let v: serde_json::Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
            Ok(())
        } else {
            Err(v.get("error").and_then(|s| s.as_str()).unwrap_or("Bilinmeyen hata").to_string())
        }
    }

    pub fn poll(&self) -> Option<Poll> {
        let mut g = self.inner.lock().unwrap();
        if g.conn.is_none() {
            return None;
        }
        let line = Self::roundtrip(&mut g, "poll").ok()?;
        match serde_json::from_str::<Poll>(&line) {
            Ok(mut p) => {
                drop_unread(&mut p.sensors);
                // In the same step, so that the window never sees a reading without the marks.
                mark_modes(&mut p.controls, &g.on_curve);
                for c in p.controls.iter_mut() {
                    c.label = g.fan_names.get(&c.id).cloned();
                }
                g.last = p.clone();
                Some(p)
            }
            Err(e) => {
                g.message = Some(format!("Geçersiz köprü yanıtı: {e}"));
                None
            }
        }
    }

    /// Per-app traffic and rule status from the last poll.
    pub fn net(&self) -> NetView {
        let g = self.inner.lock().unwrap();
        NetView {
            running: g.conn.is_some(),
            elevated: g.elevated,
            available: g.last.net_available,
            error: g.last.net_error.clone(),
            apps: g.last.net_apps.clone(),
            rules: match (&g.rules_error, g.last.net_rules.clone()) {
                (Some(e), r) => Some(NetRulesStatus { error: Some(e.clone()), ..r.unwrap_or_default() }),
                (None, r) => r,
            },
        }
    }

    /// Hands the wanted network rules to an elevated bridge when they differ from what this
    /// connection already has. Returns Some(result) only when something was sent.
    pub fn sync_net_rules(&self, lines: &str) -> Option<Result<(), String>> {
        let mut g = self.inner.lock().unwrap();
        if g.conn.is_none() || !g.elevated || g.rules_sent.as_deref() == Some(lines) {
            return None;
        }
        let cmd = if lines.is_empty() {
            "netrules".to_string()
        } else {
            format!("netrules {}", b64(lines.as_bytes()))
        };
        let result = Self::roundtrip(&mut g, &cmd).and_then(|line| {
            let v: serde_json::Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            if v.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
                Ok(())
            } else {
                Err(v.get("error").and_then(|s| s.as_str()).unwrap_or("Bilinmeyen hata").to_string())
            }
        });
        // A refused set is not retried every second; it goes again once the rules change.
        if g.conn.is_some() {
            g.rules_sent = Some(lines.to_string());
        }
        g.rules_error = result.as_ref().err().cloned();
        Some(result)
    }

    /// The user's names for fans, by control id; every reading carries them from now on.
    pub fn set_fan_names(&self, names: std::collections::HashMap<String, String>) {
        self.inner.lock().unwrap().fan_names = names;
    }

    /// The limit our presets and curves keep to from now on, for the UI.
    pub fn set_fan_limit(&self, limit: Option<f32>) {
        self.inner.lock().unwrap().fan_limit = limit;
    }

    pub fn fan_limit(&self) -> Option<f32> {
        self.inner.lock().unwrap().fan_limit
    }

    /// The controls driven by an app-side preset or curve from now on; the UI shows mode "curve".
    pub fn mark_curve_modes(&self, ids: &[String]) {
        let mut g = self.inner.lock().unwrap();
        g.on_curve = ids.to_vec();
        mark_modes(&mut g.last.controls, ids);
    }

    pub fn stop(&self) {
        let mut g = self.inner.lock().unwrap();
        g.generation += 1;
        if g.conn.is_some() {
            // The helper hands every fan back to automatic control before exiting.
            let _ = Self::roundtrip(&mut g, "quit");
        }
        g.rules_sent = None;
        g.conn = None;
        *self.light.lock().unwrap() = None;
        if let Some(mut child) = g.child.take() {
            let _ = child.wait();
        }
        g.status = "stopped".into();
        g.message = None;
        g.elevated = false;
        g.last = Poll::default();
    }
}

/// Waits until no helper process is left (its files are in use until then).
pub fn wait_gone(limit: Duration) -> bool {
    crate::util::wait_until(limit, || !crate::util::process_running("PcmBridge.exe"))
}
