//! Client for PcmBridge.exe — the (optionally elevated) helper that hosts
//! LibreHardwareMonitor sensors, fan control and the ETW frame-time listener.
//!
//! The app listens on a loopback port and the helper connects back with a one-time
//! token, then answers line-based commands with one JSON line each.

use crate::util::wide;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};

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

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Poll {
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
}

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

struct Inner {
    status: String,
    elevated: bool,
    message: Option<String>,
    conn: Option<Conn>,
    last: Poll,
    child: Option<std::process::Child>,
    generation: u64,
}

#[derive(Clone)]
pub struct Bridge {
    inner: Arc<Mutex<Inner>>,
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

fn launch_elevated(exe: &PathBuf, args: &str) -> Result<(), String> {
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
        if ShellExecuteExW(&mut info) == 0 {
            let err = std::io::Error::last_os_error();
            return Err(if err.raw_os_error() == Some(1223) {
                "Yönetici izni (UAC) reddedildi".into()
            } else {
                format!("Yardımcı süreç başlatılamadı: {err}")
            });
        }
    }
    Ok(())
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
            })),
        }
    }

    pub fn is_running(&self) -> bool {
        self.inner.lock().unwrap().conn.is_some()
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
                g.message = Some("PcmBridge.exe bulunamadı (pnpm bridge ile derleyin)".into());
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
                Ok((conn, is_elevated, child)) => {
                    g.conn = Some(conn);
                    g.child = child;
                    g.elevated = is_elevated;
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
    ) -> Result<(Conn, bool, Option<std::process::Child>), String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = random_token();
        let args = format!("--connect {port} --token {token} --parent {}", std::process::id());
        let mut child = None;
        if elevated {
            launch_elevated(exe, &args)?;
        } else {
            child = Some(
                std::process::Command::new(exe)
                    .args(args.split(' '))
                    .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                    .spawn()
                    .map_err(|e| format!("Yardımcı süreç başlatılamadı: {e}"))?,
            );
        }
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            if self.inner.lock().unwrap().generation != generation {
                return Err("İptal edildi".into());
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).ok();
                    // The helper says hello after opening the hardware, which may take a while
                    // under load; commands after that get a short timeout.
                    let left = deadline.saturating_duration_since(Instant::now()).max(Duration::from_secs(20));
                    stream.set_read_timeout(Some(left)).ok();
                    stream.set_write_timeout(Some(Duration::from_secs(3))).ok();
                    stream.set_nodelay(true).ok();
                    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() {
                        continue;
                    }
                    stream.set_read_timeout(Some(Duration::from_secs(8))).ok();
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 3 && parts[0] == "hello" && parts[1] == token {
                        return Ok((Conn { reader, writer: stream }, parts[2] == "1", child));
                    }
                    // Wrong token: not our helper, keep waiting.
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return Err("Yardımcı süreç bağlanmadı (zaman aşımı)".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    fn roundtrip(g: &mut Inner, cmd: &str) -> Result<String, String> {
        let conn = g.conn.as_mut().ok_or("Sensör köprüsü çalışmıyor")?;
        let io = (|| -> std::io::Result<String> {
            conn.writer.write_all(cmd.as_bytes())?;
            conn.writer.write_all(b"\n")?;
            conn.writer.flush()?;
            let mut line = String::new();
            let n = conn.reader.read_line(&mut line)?;
            if n == 0 {
                return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "closed"));
            }
            Ok(line)
        })();
        match io {
            Ok(line) => Ok(line),
            Err(e) => {
                g.conn = None;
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
        let v: serde_json::Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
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
            Ok(p) => {
                g.last = p.clone();
                Some(p)
            }
            Err(e) => {
                g.message = Some(format!("Geçersiz köprü yanıtı: {e}"));
                None
            }
        }
    }

    /// Marks controls driven by an app-side curve so the UI shows mode "curve".
    pub fn mark_curve_modes(&self, ids: &[String]) {
        let mut g = self.inner.lock().unwrap();
        for c in g.last.controls.iter_mut() {
            if ids.contains(&c.id) {
                c.mode = "curve".into();
            }
        }
    }

    pub fn stop(&self) {
        let mut g = self.inner.lock().unwrap();
        g.generation += 1;
        if g.conn.is_some() {
            // The helper hands every fan back to automatic control before exiting.
            let _ = Self::roundtrip(&mut g, "quit");
        }
        g.conn = None;
        if let Some(mut child) = g.child.take() {
            let _ = child.wait();
        }
        g.status = "stopped".into();
        g.message = None;
        g.elevated = false;
        g.last = Poll::default();
    }
}
