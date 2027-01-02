//! 1 Hz sampling loop: CPU / RAM / GPU / sensors / FPS, fan curves, optimizer tick, benchmark feed.

use crate::benchmark::{self, BenchState};
use crate::bridge::{CpuLimits, Poll, Sensor};
use crate::gpu::{GpuReader, GpuSample, ThermalZones};
use crate::optimizer;
use crate::state::{AppState, ProcSnap};
use crate::util::now_ms;
use crate::winproc;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CpuSample {
    pub usage: f32,
    pub per_core: Vec<f32>,
    pub freq_mhz: f32,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MemSample {
    pub used_mb: f32,
    pub total_mb: f32,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FpsSample {
    pub pid: u32,
    pub process: String,
    pub fps: f32,
    pub low1: f32,
    pub frametime_ms: f32,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FanReading {
    pub id: String,
    pub name: String,
    pub rpm: Option<f32>,
    pub percent: Option<f32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProcSample {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub mem_mb: f32,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GameRef {
    pub id: String,
    pub name: String,
    pub pid: u32,
}

/// What held the CPU back during this sample, for the throttle timeline.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LimitSample {
    /// Sustained package power limit (AMD PPT, Intel effective PL1), W.
    pub power_limit_w: Option<f32>,
    /// "thermal", "power" or "current"; None = nothing was limiting.
    pub reason: Option<&'static str>,
}

/// Share of a limit that counts as "at the limit" (the firmware regulates just under it).
const AT_LIMIT: f32 = 0.97;

pub(crate) fn limit_sample(l: &CpuLimits) -> LimitSample {
    let at = |p: &Option<crate::bridge::LimitPair>| p.as_ref().is_some_and(|p| p.limit > 0.0 && p.value >= p.limit * AT_LIMIT);
    let hot = l.thm.as_ref().is_some_and(|t| t.limit > 0.0 && t.value > 0.0 && t.value >= t.limit - 1.5);
    let reason = if l.vendor == "intel" {
        let has = |r: &str| l.reasons.iter().any(|x| x == r);
        if has("thermal") || has("prochot") || hot {
            Some("thermal")
        } else if has("pl1") || has("pl2") || l.observed_cap_w.is_some() || at(&l.pl1) {
            // at(pl1) also covers a laptop EC limit, which the reason bits do not report.
            Some("power")
        } else {
            None
        }
    } else if hot {
        Some("thermal")
    } else if at(&l.ppt) {
        Some("power")
    } else if at(&l.tdc) || at(&l.edc) {
        Some("current")
    } else {
        None
    };
    let power_limit_w = if l.vendor == "intel" { l.pl1.as_ref() } else { l.ppt.as_ref() }
        .map(|p| p.limit)
        .filter(|w| *w > 0.0);
    LimitSample { power_limit_w, reason }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySample {
    pub t: u64,
    pub cpu: CpuSample,
    pub mem: MemSample,
    pub gpu: Option<GpuSample>,
    pub fps: Option<FpsSample>,
    pub fans: Vec<FanReading>,
    pub procs: Vec<ProcSample>,
    pub game: Option<GameRef>,
    pub limits: Option<LimitSample>,
}

const HISTORY: usize = 300;

fn pick<'a>(sensors: &'a [Sensor], hw_prefix: &str, kind: &str, prefer: &[&str]) -> Option<&'a Sensor> {
    let pool: Vec<&Sensor> = sensors
        .iter()
        .filter(|s| s.hardware_type.starts_with(hw_prefix) && s.kind == kind && s.value.is_some())
        .collect();
    for p in prefer {
        if let Some(s) = pool.iter().find(|s| s.name.to_lowercase().contains(&p.to_lowercase())) {
            return Some(s);
        }
    }
    pool.first().copied()
}

fn cpu_temp(sensors: &[Sensor]) -> Option<f32> {
    pick(sensors, "Cpu", "Temperature", &["package", "tctl", "average", "core max"])
        .or_else(|| pick(sensors, "EmbeddedController", "Temperature", &["cpu"]))
        .and_then(|s| s.value)
}

fn fill_gpu_from_sensors(g: &mut GpuSample, sensors: &[Sensor]) {
    let v = |kind: &str, prefer: &[&str]| pick(sensors, "Gpu", kind, prefer).and_then(|s| s.value);
    if g.temp_c.is_none() {
        g.temp_c = v("Temperature", &["gpu core", "core"]);
    }
    g.hotspot_c = sensors
        .iter()
        .find(|s| s.hardware_type.starts_with("Gpu") && s.kind == "Temperature" && s.name.to_lowercase().contains("hot spot"))
        .and_then(|s| s.value);
    if g.power_w.is_none() {
        g.power_w = v("Power", &["package", "total", "core"]);
    }
    if g.fan_rpm.is_none() {
        g.fan_rpm = v("Fan", &[]);
    }
    if g.fan_pct.is_none() {
        g.fan_pct = v("Control", &[]);
    }
}

pub(crate) fn curve_target(points: &[(f32, f32)], temp: f32) -> Option<f32> {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let first = pts.first()?;
    if temp <= first.0 {
        return Some(first.1);
    }
    for w in pts.windows(2) {
        if temp <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(0.001);
            return Some(w[0].1 + (w[1].1 - w[0].1) * (temp - w[0].0) / span);
        }
    }
    pts.last().map(|p| p.1)
}

/// Curve source: the hotter of CPU and GPU instead of one sensor.
pub const HOTTEST: &str = "hottest";

/// Seconds of temperature a fan curve averages over (one sample per tick).
pub(crate) const FAN_TEMP_WINDOW: usize = 8;
/// Most a curve-driven fan may change per tick, in percentage points.
pub(crate) const FAN_STEP_UP: f32 = 6.0;
pub(crate) const FAN_STEP_DOWN: f32 = 3.0;

/// Keeps a curve-driven fan from chasing every temperature spike. Laptop CPUs swing
/// 20 °C within seconds under bursty load; steering by the raw reading makes the fan
/// surge and drop every second. The curve reads the mean of the last few seconds and
/// its output moves toward the target in bounded steps, faster up than down.
#[derive(Default, Clone, Debug)]
pub struct FanSmoother {
    temps: VecDeque<f32>,
    out: Option<f32>,
}

impl FanSmoother {
    /// Records a reading and returns the mean temperature to steer by.
    pub fn temp(&mut self, t: f32) -> f32 {
        if self.temps.len() == FAN_TEMP_WINDOW {
            self.temps.pop_front();
        }
        self.temps.push_back(t);
        self.temps.iter().sum::<f32>() / self.temps.len() as f32
    }

    /// Next duty on the way to `target`; the first call goes straight there.
    pub fn step(&mut self, target: f32) -> f32 {
        let next = match self.out {
            None => target,
            Some(o) if target > o => (o + FAN_STEP_UP).min(target),
            Some(o) => (o - FAN_STEP_DOWN).max(target),
        }
        .round();
        self.out = Some(next);
        next
    }

    pub fn reset(&mut self) {
        self.temps.clear();
        self.out = None;
    }
}

/// The temperature to steer by: a rise counts at once, a fall only once it leaves the
/// hysteresis band. Until then the fan still goes where the last one sends it.
pub(crate) fn held(temp: f32, last: Option<f32>, band: f32) -> f32 {
    last.filter(|l| temp < *l && l - temp < band).unwrap_or(temp)
}

/// A duty kept under the night limit. Slowing a pump down is never worth it.
pub(crate) fn within(target: f32, limit: Option<f32>, fan: &crate::bridge::FanControl) -> f32 {
    let top = limit.filter(|_| !fan.is_pump()).unwrap_or(100.0);
    target.clamp(0.0, top)
}

pub(crate) fn hotter(cpu: Option<f32>, gpu: Option<f32>) -> Option<f32> {
    match (cpu, gpu) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

/// `hottest`: the hotter of CPU and GPU. `limit`: most a fan may run at now, pumps aside.
/// `busy`: a fan being tried out, which is left alone.
pub(crate) fn apply_fan_curves(state: &AppState, poll: &Poll, hottest: Option<f32>, limit: Option<f32>, busy: Option<&str>) {
    let mut curves = state.fan_curves.lock().unwrap();
    let mut curve_ids = Vec::new();
    for c in curves.iter_mut().filter(|c| c.enabled) {
        let Some(control) = poll.controls.iter().find(|k| k.id == c.control_id) else { continue };
        curve_ids.push(c.control_id.clone());
        if busy == Some(c.control_id.as_str()) {
            continue;
        }
        let temp = if c.source_sensor_id == HOTTEST {
            hottest
        } else {
            poll.sensors.iter().find(|s| s.id == c.source_sensor_id).and_then(|s| s.value)
        };
        let Some(temp) = temp else {
            // Lost the temperature source: never leave a fan pinned to a stale value.
            if c.last_percent.take().is_some() {
                let _ = state.bridge.command(&format!("auto {}", c.control_id));
            }
            c.smoother.reset();
            continue;
        };
        let temp = c.smoother.temp(temp);
        let temp = held(temp, c.last_temp, c.hysteresis_c);
        let Some(target) = curve_target(&c.points, temp) else { continue };
        let target = c.smoother.step(within(target, limit, control));
        c.last_temp = Some(temp);
        if c.last_percent.map(|p| (p - target).abs() >= 1.0).unwrap_or(true)
            && state.bridge.command(&format!("set {} {}", c.control_id, target)).is_ok()
        {
            c.last_percent = Some(target);
        }
    }
    drop(curves);
    state.bridge.mark_curve_modes(&curve_ids);
}

struct FrameWindow {
    frames: VecDeque<f32>,
    total_ms: f32,
}

impl FrameWindow {
    fn push(&mut self, frames: &[f32]) {
        for f in frames {
            self.frames.push_back(*f);
            self.total_ms += *f;
        }
        while self.total_ms > 10_000.0 && self.frames.len() > 1 {
            if let Some(f) = self.frames.pop_front() {
                self.total_ms -= f;
            }
        }
    }
    fn low1(&self) -> f32 {
        if self.frames.len() < 20 {
            return 0.0;
        }
        let mut v: Vec<f32> = self.frames.iter().cloned().collect();
        v.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        let n = (v.len() / 100).max(1);
        1000.0 / (v[..n].iter().sum::<f32>() / n as f32)
    }
}

pub fn spawn(app: AppHandle, state: Arc<AppState>) {
    std::thread::Builder::new()
        .name("telemetry".into())
        .spawn(move || run(app, state))
        .expect("telemetry thread");
}

/// Fan setup in force, so cooling is only compared under the same one.
pub(crate) fn fan_setup(state: &AppState, game: Option<&str>) -> u32 {
    let preset = {
        let s = state.settings.lock().unwrap();
        let look = game.and_then(|id| s.game_looks.get(id)).map(|l| l.fan_preset.clone()).filter(|p| p != "none");
        look.or_else(|| (game.is_some() && s.game_fan_preset != "none").then(|| s.game_fan_preset.clone())).unwrap_or_else(|| s.fan_preset.clone())
    };
    let curves: Vec<_> = if preset == "custom" {
        state.fan_curves.lock().unwrap().iter().map(|c| format!("{}{}{}{:?}", c.control_id, c.enabled, c.source_sensor_id, c.points)).collect()
    } else {
        vec![]
    };
    let night = state.bridge.fan_limit().map(|l| format!("|max{l}")).unwrap_or_default();
    crate::cooling::setup_id(&format!("{preset}|{}{night}", curves.join("|")))
}

/// Cooling health, hardware errors and programs new to the internet.
fn watch_health(state: &AppState, s: &TelemetrySample, tick: u64, bridge: bool, notify: &mut dyn FnMut(&str, String)) {
    use crate::cooling::{self, Part};
    let in_game = s.game.is_some();
    let (cooling_alert, new_app_alert, hardware_alert) = {
        let s = state.settings.lock().unwrap();
        (s.cooling_alert, s.new_app_alert, s.hardware_alert)
    };
    let day = cooling::day_of(s.t, crate::sensorlog::local_offset_ms());
    let setup = fan_setup(state, s.game.as_ref().map(|g| g.id.as_str()));
    {
        let mut c = state.cooling.lock().unwrap();
        c.feed(Part::Cpu, s.cpu.power_w, s.cpu.temp_c, setup, day);
        let g = s.gpu.as_ref();
        c.feed(Part::Gpu, g.and_then(|g| g.power_w), g.and_then(|g| g.temp_c), setup, day);
        // Every half hour, never over a game.
        if cooling_alert && !in_game && tick % 1800 == 120 {
            for (part, diff) in c.due_alerts(day) {
                notify(cooling::TITLE, cooling::body(part, diff));
            }
        }
    }
    // Reading the log takes a few hundredths of a second; what happens in a game is told after it.
    if !in_game && tick % 60 == 30 {
        let news = state.whea.lock().unwrap().look(crate::util::now_ms());
        if hardware_alert && !news.is_empty() {
            notify(crate::whea::TITLE, crate::whea::body(&news, crate::i18n::en()));
        }
    }
    if bridge && tick % 3 == 0 {
        let apps = state.bridge.net().apps;
        let mut n = state.new_apps.lock().unwrap();
        n.feed(&apps, s.t);
        if !in_game && crate::toasts::get() != 0 {
            if let Some(text) = n.take_notice().filter(|_| new_app_alert) {
                notify(crate::newapps::TITLE, text);
            }
        }
    }
}

/// Tells the window when another program drives the lights or fans that we drive.
fn watch_conflicts(app: &AppHandle, state: &AppState, procs: &[ProcSnap], poll: Option<&crate::bridge::Poll>) {
    let (rgb, preset, ignored) = {
        let s = state.settings.lock().unwrap();
        (s.rgb.is_some(), s.fan_preset.clone(), s.ignored_rivals.clone())
    };
    let lights = rgb && poll.and_then(|p| p.rgb.as_ref()).is_some_and(|r| r.supported);
    let driven = match preset.as_str() {
        "auto" => false,
        "custom" => state.fan_curves.lock().unwrap().iter().any(|c| c.enabled),
        _ => true,
    };
    let fans = driven && poll.is_some_and(|p| !p.controls.is_empty());
    let mut c = state.conflicts.lock().unwrap();
    if c.feed(procs, lights, fans, &ignored) {
        let _ = app.emit("rivals", c.view());
    }
}

/// CPU load is measured between two readings; one taken right after the other always says 100%.
fn start_measuring(sys: &mut System) {
    sys.refresh_cpu_all();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
}

fn run(app: AppHandle, state: Arc<AppState>) {
    let mut sys = System::new();
    let mut gpu = GpuReader::new(&state.hardware.gpus);
    let mut zones = ThermalZones::new();
    let logical = state.hardware.cpu.logical_cores.max(1) as f32;
    let own_pid = std::process::id();
    let mut windows: HashMap<u32, FrameWindow> = HashMap::new();
    let mut tick: u64 = 0;
    let mut automation = crate::automation::Automation::default();
    let mut rivals = crate::rivals::LightWatch::default();
    let mut guard_shown = crate::guard::GuardView::default();
    let mut turbo_shown = None;
    let mut fullscreen = crate::overlay::FullscreenWatch::default();
    let mut power_source = crate::powersource::PowerSourceWatch::default();
    let mut sensor_log = crate::sensorlog::SensorLog::new(&state.data_dir);
    let mut sensor_log_failed = false;
    let mut load_log = crate::loadlog::LoadLog::new(&state.data_dir);
    let mut load_log_failed = false;
    let mut sessions = crate::sessions::Tracker::new(&state.data_dir, now_ms());
    let mut bridge_failure: Option<String> = None;
    start_measuring(&mut sys);

    loop {
        let started = Instant::now();
        tick += 1;

        sys.refresh_cpu_all();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        let procs: Vec<ProcSnap> = sys
            .processes()
            .iter()
            .map(|(pid, p)| ProcSnap {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().to_string(),
                exe: p.exe().map(|e| e.to_path_buf()),
                cpu: p.cpu_usage() / logical,
                mem_mb: p.memory() as f32 / 1048576.0,
                start_time: p.start_time(),
            })
            .collect();

        // Game detection + optimizer every other tick.
        if tick % 2 == 0 {
            if optimizer::tick(&state, &procs) {
                let _ = app.emit("games", state.games.lock().unwrap().clone());
                let enabled = state.settings.lock().unwrap().auto_optimize;
                let _ = app.emit("optimizer", state.optimizer.lock().unwrap().view(enabled));
            }
            // After the optimizer, so a game that just ended has already handed back the plan.
            let changes = power_source.tick(&state);
            if !changes.is_empty() {
                let mut opt = state.optimizer.lock().unwrap();
                for (level, msg) in changes {
                    opt.log(level, msg);
                }
                let enabled = state.settings.lock().unwrap().auto_optimize;
                let _ = app.emit("optimizer", opt.view(enabled));
            }
            // Screen colour mode: applied on change, re-applied when Windows resets the ramp.
            let mode = state.settings.lock().unwrap().display_color_mode.clone();
            let mut keeper = crate::colorramp::KEEPER.lock().unwrap();
            if keeper.tick(&mode).is_some() {
                let _ = app.emit("color-mode", keeper.status());
            }
        }
        let game = state.optimizer.lock().unwrap().active_game();
        let running_game_pids: Vec<u32> = match &game {
            Some((id, _, _)) => state.optimizer.lock().unwrap().view(true).session.filter(|s| &s.game_id == id).map(|s| s.pids).unwrap_or_default(),
            None => vec![],
        };

        // Windows keys: swallowed only while the game itself is in front (alt-tab gives them back).
        let block_win = state.settings.lock().unwrap().block_win_key_in_game
            && crate::winproc::foreground_pid().is_some_and(|p| running_game_pids.contains(&p));
        if block_win != crate::keyhook::win_blocked() {
            crate::keyhook::set_block_win(block_win);
        }

        let names = state.settings.lock().unwrap().fan_info.iter().filter(|(_, f)| !f.name.is_empty()).map(|(id, f)| (id.clone(), f.name.clone())).collect();
        state.bridge.set_fan_names(names);
        let poll = state.bridge.poll();
        let sensors: &[Sensor] = poll.as_ref().map(|p| p.sensors.as_slice()).unwrap_or(&[]);

        // Per-app network rules: some only while a game runs; the bridge gets a new set when it changes.
        if poll.is_some() {
            let rules = state.settings.lock().unwrap().net_rules.clone();
            if let Some(e) = crate::netrules::sync(&state.bridge, &state.data_dir, &rules, game.is_some()) {
                crate::errlog::error(format!("net rules: {e}"));
            }
        }

        let mut gpu_sample = gpu.sample();
        if let Some(g) = gpu_sample.as_mut() {
            fill_gpu_from_sensors(g, sensors);
        }

        // FPS: the game if one is tracked, otherwise whatever presents in the foreground.
        let mut fps = None;
        let mut bench_frames: Vec<f32> = Vec::new();
        if let Some(p) = &poll {
            let candidates: Vec<_> = p
                .fps
                .iter()
                .filter(|f| f.pid != own_pid && !f.name.eq_ignore_ascii_case("dwm.exe") && !f.name.eq_ignore_ascii_case("dwm"))
                .collect();
            for f in &candidates {
                windows.entry(f.pid).or_insert_with(|| FrameWindow { frames: VecDeque::new(), total_ms: 0.0 }).push(&f.frames);
            }
            windows.retain(|pid, _| candidates.iter().any(|f| f.pid == *pid));
            let fg = winproc::foreground_pid();
            let chosen = candidates
                .iter()
                .filter(|f| running_game_pids.contains(&f.pid))
                .max_by(|a, b| a.fps.partial_cmp(&b.fps).unwrap_or(std::cmp::Ordering::Equal))
                .or_else(|| candidates.iter().find(|f| Some(f.pid) == fg));
            if let Some(f) = chosen {
                if f.fps > 0.0 {
                    bench_frames = f.frames.clone();
                    fps = Some(FpsSample {
                        pid: f.pid,
                        process: f.name.clone(),
                        fps: f.fps,
                        low1: windows.get(&f.pid).map(|w| w.low1()).unwrap_or(0.0),
                        frametime_ms: if f.frames.is_empty() { 1000.0 / f.fps } else { f.frames.iter().sum::<f32>() / f.frames.len() as f32 },
                    });
                }
            }
        } else {
            windows.clear();
        }

        // Fans: controls first (they carry rpm + duty), then bare tach sensors.
        let mut fans: Vec<FanReading> = Vec::new();
        if let Some(p) = &poll {
            let mut used = Vec::new();
            for c in &p.controls {
                if let Some(id) = &c.fan_sensor_id {
                    used.push(id.clone());
                }
                fans.push(FanReading { id: c.id.clone(), name: c.shown_name().to_string(), rpm: c.rpm, percent: c.percent });
            }
            for s in p.sensors.iter().filter(|s| s.kind == "Fan" && !used.contains(&s.id)) {
                fans.push(FanReading { id: s.id.clone(), name: s.name.clone(), rpm: s.value, percent: None });
            }
        }

        let mut top: Vec<&ProcSnap> = procs.iter().filter(|p| p.pid != 0).collect();
        top.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal));

        let sample = TelemetrySample {
            t: now_ms(),
            cpu: CpuSample {
                usage: sys.global_cpu_usage(),
                per_core: sys.cpus().iter().map(|c| c.cpu_usage()).collect(),
                freq_mhz: sys.cpus().first().map(|c| c.frequency() as f32).unwrap_or(0.0),
                // Bridge sensors first; without the bridge, the ACPI thermal zone (no admin needed).
                // The zone is sampled every tick so it is already trusted when it is needed.
                temp_c: {
                    let zone = zones.as_mut().and_then(|z| z.sample());
                    cpu_temp(sensors).or(zone)
                },
                // Without driver access the RAPL counters read as a flat 0.
                power_w: pick(sensors, "Cpu", "Power", &["package"]).and_then(|s| s.value).filter(|w| *w > 0.0),
            },
            mem: MemSample {
                used_mb: sys.used_memory() as f32 / 1048576.0,
                total_mb: sys.total_memory() as f32 / 1048576.0,
            },
            gpu: gpu_sample,
            fps,
            fans,
            procs: top
                .iter()
                .take(8)
                .map(|p| ProcSample { pid: p.pid, name: p.name.clone(), cpu: p.cpu, mem_mb: p.mem_mb })
                .collect(),
            game: game.map(|(id, name, pid)| GameRef { id, name, pid }),
            limits: poll.as_ref().and_then(|p| p.cpu_limits.as_ref()).map(limit_sample),
        };

        let mut notify = |title: &str, body: String| {
            use tauri_plugin_notification::NotificationExt;
            let _ = app.notification().builder().title(crate::i18n::tr(title)).body(body).show();
        };
        if rivals.feed(&procs) {
            automation.resend_lights(&state);
        }
        if tick % 5 == 0 {
            watch_conflicts(&app, &state, &procs, poll.as_ref());
        }
        let gpu_temp = sample.gpu.as_ref().and_then(|g| g.temp_c);
        // Before the automation: it runs the fans at full speed while the guard asks for it.
        let guard = crate::guard::act(&state, poll.as_ref(), sample.cpu.temp_c, gpu_temp, &mut notify);
        if guard != guard_shown {
            let _ = app.emit("guard", &guard);
            guard_shown = guard;
        }
        if crate::fantest::act(&state, poll.as_ref(), sample.cpu.temp_c, gpu_temp) {
            let settings = state.settings.lock().unwrap().clone();
            let _ = app.emit("settings", settings);
        }
        automation.tick(
            &mut notify,
            &state,
            poll.as_ref(),
            sample.cpu.temp_c,
            gpu_temp,
            sample.game.as_ref().map(|g| g.id.as_str()),
        );
        let turbo = state.turbo.lock().unwrap().left();
        if turbo != turbo_shown {
            let _ = app.emit("turbo", turbo);
            turbo_shown = turbo;
        }
        // The power plan can be changed from anywhere, so this is not only done on our own changes.
        if tick % 3 == 0 {
            crate::sync_tray(&app, false);
        }

        let in_front = crate::winproc::foreground_pid().is_some_and(|p| running_game_pids.contains(&p));
        let playing = sample.game.as_ref().map(|g| (g.id.as_str(), g.name.as_str()));
        crate::overlay::watch_fullscreen(&app, &state, &mut fullscreen, playing, in_front, &mut notify);

        let failure = state.bridge.failure();
        if failure != bridge_failure {
            if let Some(e) = &failure {
                crate::errlog::error(format!("sensör köprüsü: {e}"));
            }
            bridge_failure = failure;
        }

        // Play history: the game's own frames, and only while it is in front.
        let frames: &[f32] = if in_front && sample.fps.as_ref().is_some_and(|f| running_game_pids.contains(&f.pid)) { &bench_frames } else { &[] };
        let ended = sessions.tick(playing, &sample, frames, sample.t);
        if !ended.is_empty() {
            let _ = app.emit("sessions", ());
            if state.settings.lock().unwrap().game_summary_alert {
                let all = crate::sessions::list(&state.data_dir);
                // One left over from before a restart is saved quietly.
                for s in ended.iter().filter(|s| sample.t.saturating_sub(s.ended_at) < 600_000) {
                    if let Some(l) = all.iter().find(|l| l.summary.id == s.id) {
                        notify(crate::sessions::TITLE, crate::sessions::body(l));
                    }
                }
            }
        }

        watch_health(&state, &sample, tick, poll.is_some(), &mut notify);
        let check_updates = state.settings.lock().unwrap().check_updates;
        let (due, installing) = {
            let updates = app.state::<crate::update::Updates>();
            let mut watch = updates.0.lock().unwrap();
            (watch.due(Instant::now(), check_updates), watch.view.installing.is_some())
        };
        if due {
            crate::look_for_update(&app);
        }
        crate::window::tidy(&app, installing);
        crate::overlay::sync(&app, &state, sample.game.is_some() || sample.fps.is_some(), tick);

        if state.settings.lock().unwrap().sensor_log {
            match sensor_log.write(&sample) {
                Ok(()) => sensor_log_failed = false,
                Err(e) if !sensor_log_failed => {
                    sensor_log_failed = true;
                    crate::errlog::error(format!("sensor log: {e}"));
                }
                Err(_) => {}
            }
        } else {
            sensor_log.close();
        }
        if state.settings.lock().unwrap().load_history {
            match load_log.feed(&sample, &procs) {
                Ok(()) => load_log_failed = false,
                Err(e) if !load_log_failed => {
                    load_log_failed = true;
                    crate::errlog::error(format!("load history: {e}"));
                }
                Err(_) => {}
            }
        } else {
            load_log.stop();
        }

        *state.procs.lock().unwrap() = procs;
        {
            let mut h = state.history.lock().unwrap();
            h.push_back(sample.clone());
            while h.len() > HISTORY {
                h.pop_front();
            }
        }
        let _ = app.emit("telemetry", &sample);

        // Benchmark feed.
        let finished = {
            let mut b = state.benchmark.lock().unwrap();
            if let Some(run) = b.as_mut() {
                run.push(&sample, &bench_frames);
                let _ = app.emit("benchmark", run.state());
                if run.done() { b.take() } else { None }
            } else {
                None
            }
        };
        if let Some(run) = finished {
            let _ = app.emit("benchmark", BenchState::default());
            match benchmark::finish(&state.data_dir, run) {
                Ok(id) => {
                    let _ = app.emit("benchmark-done", id);
                }
                Err(e) => crate::errlog::error(format!("benchmark save failed: {e}")),
            }
        }

        if tick % 3 == 0 {
            if let Some(tray) = app.tray_by_id("main") {
                let mut tip = format!("PC Monitor\nCPU {:.0}%", sample.cpu.usage);
                if let Some(t) = sample.cpu.temp_c {
                    tip.push_str(&format!(" · {t:.0}°C"));
                }
                if let Some(g) = &sample.gpu {
                    tip.push_str(&format!("\nGPU {:.0}%", g.usage.unwrap_or(0.0)));
                    if let Some(t) = g.temp_c {
                        tip.push_str(&format!(" · {t:.0}°C"));
                    }
                }
                if let Some(f) = &sample.fps {
                    tip.push_str(&format!("\n{:.0} FPS", f.fps));
                }
                let _ = tray.set_tooltip(Some(tip));
            }
        }

        let elapsed = started.elapsed();
        if elapsed < Duration::from_millis(1000) {
            std::thread::sleep(Duration::from_millis(1000) - elapsed);
        }
    }
}

#[cfg(test)]
mod cpu_tests {
    use super::*;

    /// It used to be 100% whatever the computer was doing: a spike at the start of every graph.
    #[test]
    fn the_first_cpu_reading_is_a_real_one() {
        let first = || {
            let mut sys = System::new();
            start_measuring(&mut sys);
            sys.refresh_cpu_all();
            sys.global_cpu_usage()
        };
        // Three tries: the computer may really be busy for a moment.
        let seen: Vec<f32> = (0..3).map(|_| first()).collect();
        assert!(seen.iter().any(|u| *u < 99.0), "always full: {seen:?}");
    }
}

#[cfg(test)]
mod limit_tests {
    use super::*;
    use crate::bridge::LimitPair;

    fn pair(limit: f32, value: f32) -> Option<LimitPair> {
        Some(LimitPair { limit, value })
    }

    #[test]
    fn amd_reasons() {
        let base = CpuLimits { vendor: "amd".into(), ppt: pair(200.0, 80.0), tdc: pair(160.0, 50.0), edc: pair(225.0, 100.0), thm: pair(95.0, 60.0), ..Default::default() };
        assert_eq!(limit_sample(&base), LimitSample { power_limit_w: Some(200.0), reason: None });
        let power = CpuLimits { ppt: pair(200.0, 198.0), ..base.clone() };
        assert_eq!(limit_sample(&power).reason, Some("power"));
        let current = CpuLimits { edc: pair(225.0, 224.0), ..base.clone() };
        assert_eq!(limit_sample(&current).reason, Some("current"));
        // Thermal wins over power when both hold.
        let hot = CpuLimits { thm: pair(95.0, 94.0), ppt: pair(200.0, 199.0), ..base };
        assert_eq!(limit_sample(&hot).reason, Some("thermal"));
    }

    #[test]
    fn intel_reasons() {
        let base = CpuLimits { vendor: "intel".into(), pl1: pair(45.0, 20.0), pl2: pair(95.0, 20.0), thm: pair(100.0, 60.0), ..Default::default() };
        assert_eq!(limit_sample(&base), LimitSample { power_limit_w: Some(45.0), reason: None });
        let bits = CpuLimits { reasons: vec!["pl2".into()], ..base.clone() };
        assert_eq!(limit_sample(&bits).reason, Some("power"));
        // Held at an EC limit: no reason bit, but the package sits at the effective PL1.
        let ec = CpuLimits { pl1: pair(45.0, 44.6), ..base.clone() };
        assert_eq!(limit_sample(&ec).reason, Some("power"));
        let observed = CpuLimits { observed_cap_w: Some(45.0), ..base.clone() };
        assert_eq!(limit_sample(&observed).reason, Some("power"));
        let hot = CpuLimits { reasons: vec!["pl1".into(), "prochot".into()], ..base };
        assert_eq!(limit_sample(&hot).reason, Some("thermal"));
    }
}
