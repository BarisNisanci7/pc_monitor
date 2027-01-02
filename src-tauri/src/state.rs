use crate::benchmark::Run;
use crate::bridge::Bridge;
use crate::games::Game;
use crate::hardware::HardwareProfile;
use crate::optimizer::Optimizer;
use crate::telemetry::{FanSmoother, TelemetrySample};
use crate::util::{load_json, save_json_backed, LoadProblem};
use crate::winproc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub auto_optimize: bool,
    pub power_plan_on_game: String,
    pub game_priority: String,
    pub pin_game_to_preferred: bool,
    pub background_apps: Vec<String>,
    pub background_priority: String,
    pub pin_background: bool,
    pub start_bridge_on_launch: bool,
    pub bridge_elevated: bool,
    pub ec_fan_control: bool,
    pub benchmark_hotkey: String,
    pub benchmark_seconds: u32,
    pub minimize_to_tray: bool,
    pub fan_preset: String,
    pub game_fan_preset: String,
    pub temp_alert_cpu_c: f32,
    pub temp_alert_gpu_c: f32,
    pub autostart: bool,
    pub rgb: Option<RgbConfig>,
    pub overlay: OverlayConfig,
    /// Ask GitHub for a newer release at start-up.
    pub check_updates: bool,
    /// Release the user chose to skip ("Bu sürümü atla").
    pub skipped_update: String,
    /// Write every telemetry sample to a daily CSV under <data>/sensor-logs.
    pub sensor_log: bool,
    /// Keep the load of the processor, graphics card and memory for 30 days (loadlog.rs).
    pub load_history: bool,
    /// Notify once per game session when the CPU stays throttled (power, current or heat).
    pub throttle_alert: bool,
    /// Notify with a summary when a game closes (sessions are recorded either way).
    pub game_summary_alert: bool,
    /// Notify when a part runs warmer than before at the same load.
    pub cooling_alert: bool,
    /// Notify when a program goes on the internet for the first time.
    pub new_app_alert: bool,
    /// Notify when Windows writes down a hardware error (WHEA).
    pub hardware_alert: bool,
    /// Host the network card pings (empty = no ping).
    pub ping_host: String,
    /// Read the Wi-Fi network name, standard and rates (Windows asks for location access).
    pub wifi_details: bool,
    /// Per-app upload limits and internet blocks.
    pub net_rules: Vec<crate::netrules::NetRule>,
    /// Screen colour mode through the gamma ramp: standard | reading | warm | night.
    pub display_color_mode: String,
    /// Key remaps and macros.
    pub keys: crate::keyhook::KeysConfig,
    /// Telemetry panel widgets and their sizes.
    pub panel_layout: PanelLayout,
    /// UI language: "tr" | "en". New installs start in English; a settings file from before
    /// this option existed belongs to someone who has been using the Turkish interface.
    #[serde(default = "turkish")]
    pub language: String,
    /// The welcome screen has been answered. A settings file from before it belongs to someone
    /// who already uses the app.
    pub welcomed: bool,
    /// The user knows that a closed window leaves the app in the tray.
    pub told_tray: bool,
    /// Swallow the Windows keys while a game is in front.
    pub block_win_key_in_game: bool,
    /// Turn Windows notifications off for the length of a game session.
    pub mute_notifications_in_game: bool,
    /// Power plan / refresh rate per power source (laptops).
    pub power_source: PowerSourceConfig,
    /// Turn the lights off while locked, when idle or during set hours.
    pub light_schedule: crate::lightsched::LightSchedule,
    /// Per-game fan preset / lighting, by game id; applied while that game's session runs.
    pub game_looks: std::collections::HashMap<String, GameLook>,
    /// Programs (executable names) the user does not want to be warned about.
    pub ignored_rivals: Vec<String>,
    /// Warnings about stopped fans, full speed and shutdown at critical heat.
    pub guard: crate::guard::GuardConfig,
    /// Most the fans may run at during set hours.
    pub fan_night: crate::nightfan::NightLimit,
    /// Names and measurements of fans, by control id.
    pub fan_info: HashMap<String, crate::fantest::FanInfo>,
    /// Fan preset, power plan and lighting behind one button.
    pub quick_profiles: crate::quickprofile::Profiles,
    pub shortcuts: crate::shortcuts::Shortcuts,
    /// The user switched the lights off for now; `rgb` keeps what they go back to.
    pub lights_off: bool,
}

/// A game's own fans and lights. fan_preset "none" = the general in-game preset; rgb None = the usual lighting.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameLook {
    pub fan_preset: String,
    pub rgb: Option<RgbConfig>,
}

impl Default for GameLook {
    fn default() -> Self {
        Self { fan_preset: "none".into(), rgb: None }
    }
}

/// What to switch when the laptop is plugged in or unplugged. "none" / 0 = leave alone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PowerSourceConfig {
    pub enabled: bool,
    pub ac_plan: String,
    pub battery_plan: String,
    pub ac_refresh_hz: u32,
    pub battery_refresh_hz: u32,
}

impl Default for PowerSourceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            ac_plan: "none".into(),
            battery_plan: "none".into(),
            ac_refresh_hz: 0,
            battery_refresh_hz: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayItem {
    pub id: String,
    pub enabled: bool,
    #[serde(default)]
    pub graph: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlayConfig {
    pub enabled: bool,
    pub only_in_game: bool,
    pub position: String,
    pub offset_x: f64,
    pub offset_y: f64,
    pub monitor: usize,
    pub layout: String,
    pub scale: f64,
    pub bg_opacity: f64,
    pub color: String,
    pub show_labels: bool,
    pub color_by_value: bool,
    pub hotkey: String,
    pub items: Vec<OverlayItem>,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        let item = |id: &str, enabled: bool, graph: bool| OverlayItem { id: id.into(), enabled, graph };
        Self {
            enabled: false,
            only_in_game: false,
            position: "topLeft".into(),
            offset_x: 12.0,
            offset_y: 12.0,
            monitor: 0,
            layout: "vertical".into(),
            scale: 1.0,
            bg_opacity: 0.55,
            color: "#22d3c5".into(),
            show_labels: true,
            color_by_value: true,
            hotkey: "Ctrl+Alt+O".into(),
            items: vec![
                item("fps", true, true),
                item("low1", true, false),
                item("frametime", true, true),
                item("gpuUsage", true, false),
                item("gpuTemp", true, false),
                item("gpuPower", false, false),
                item("gpuHotspot", false, false),
                item("gpuClock", false, false),
                item("vram", true, false),
                item("cpuUsage", true, false),
                item("cpuTemp", true, false),
                item("cpuPower", false, false),
                item("cpuFreq", false, false),
                item("ram", true, false),
                item("fan", false, false),
                item("clock", false, false),
                item("game", false, false),
            ],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RgbConfig {
    pub mode: String,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub brightness: u8,
    /// Colour stops of the temperature mode, in rising temperature; None = the built-in ramp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp_stops: Option<Vec<TempStop>>,
    /// How fast the moving modes go: 1 (slow) to 5 (fast). 3 is the speed they had before this setting.
    #[serde(default = "normal_light_speed")]
    pub speed: u8,
}

fn normal_light_speed() -> u8 {
    crate::fade::SPEED_NORMAL
}

/// One point of the temperature colour ramp: at `temp_c` the lights show (r, g, b).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TempStop {
    pub temp_c: f32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_optimize: true,
            power_plan_on_game: "none".into(),
            game_priority: "high".into(),
            pin_game_to_preferred: false,
            background_apps: ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            background_priority: "belowNormal".into(),
            pin_background: false,
            start_bridge_on_launch: false,
            bridge_elevated: true,
            ec_fan_control: false,
            benchmark_hotkey: "Ctrl+Alt+B".into(),
            benchmark_seconds: 60,
            minimize_to_tray: true,
            fan_preset: "auto".into(),
            game_fan_preset: "none".into(),
            temp_alert_cpu_c: 95.0,
            temp_alert_gpu_c: 87.0,
            autostart: false,
            rgb: None,
            overlay: OverlayConfig::default(),
            check_updates: true,
            skipped_update: String::new(),
            sensor_log: false,
            load_history: true,
            throttle_alert: true,
            game_summary_alert: true,
            cooling_alert: true,
            new_app_alert: true,
            hardware_alert: true,
            ping_host: "1.1.1.1".into(),
            wifi_details: false,
            net_rules: Vec::new(),
            display_color_mode: "standard".into(),
            keys: Default::default(),
            panel_layout: Default::default(),
            language: "en".into(),
            welcomed: true,
            told_tray: true,
            block_win_key_in_game: false,
            mute_notifications_in_game: false,
            power_source: PowerSourceConfig::default(),
            light_schedule: Default::default(),
            game_looks: Default::default(),
            ignored_rivals: Vec::new(),
            guard: Default::default(),
            fan_night: Default::default(),
            fan_info: Default::default(),
            quick_profiles: Default::default(),
            shortcuts: Default::default(),
            lights_off: false,
        }
    }
}

impl Settings {
    /// First-run defaults tuned to the detected hardware.
    pub fn for_hardware(hw: &HardwareProfile) -> Self {
        // Game mode changes the power plan and priorities, so it waits for the welcome screen.
        let mut s = Self { welcomed: false, told_tray: false, auto_optimize: false, ..Self::default() };
        // Core steering is a clear win only on asymmetric dual-CCD X3D parts; on hybrid
        // Intel the scheduler already does this, so it stays opt-in there.
        if hw.cpu.topology == "dualCcdX3d" {
            s.pin_game_to_preferred = true;
            s.pin_background = true;
        }
        if winproc::list_power_plans().iter().any(|p| p.guid == winproc::PLAN_HIGH_PERFORMANCE) {
            s.power_plan_on_game = winproc::PLAN_HIGH_PERFORMANCE.into();
        }
        s
    }

    /// Whether to explain that the app goes on in the tray; true only the first time.
    pub fn first_time_in_tray(&mut self) -> bool {
        !std::mem::replace(&mut self.told_tray, true)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FanCurve {
    pub control_id: String,
    pub enabled: bool,
    pub source_sensor_id: String,
    pub points: Vec<(f32, f32)>,
    #[serde(default)]
    pub hysteresis_c: f32,
    /// Runtime only: last temperature the curve acted on.
    #[serde(skip)]
    pub last_temp: Option<f32>,
    #[serde(skip)]
    pub last_percent: Option<f32>,
    #[serde(skip)]
    pub smoother: FanSmoother,
}

#[derive(Clone, Debug)]
pub struct ProcSnap {
    pub pid: u32,
    pub name: String,
    pub exe: Option<PathBuf>,
    pub cpu: f32,
    pub mem_mb: f32,
    pub start_time: u64,
}

pub struct AppState {
    pub hardware: HardwareProfile,
    pub data_dir: PathBuf,
    pub bridge_exe: Option<PathBuf>,
    pub settings: Mutex<Settings>,
    pub history: Mutex<VecDeque<TelemetrySample>>,
    pub bridge: Bridge,
    /// Every lighting command goes through here (fixed colours now, temperature colours faded).
    pub lighting: crate::fade::Lighting,
    pub games: Mutex<Vec<Game>>,
    pub optimizer: Mutex<Optimizer>,
    pub fan_curves: Mutex<Vec<FanCurve>>,
    pub benchmark: Mutex<Option<Run>>,
    pub procs: Mutex<Vec<ProcSnap>>,
    /// Content size last reported by the OSD page (CSS px).
    pub overlay_size: Mutex<(f64, f64)>,
    /// State files that were unreadable at startup, until the user closes the banner.
    pub load_problems: Mutex<Vec<LoadProblem>>,
    pub cooling: Mutex<crate::cooling::Cooling>,
    /// Hardware errors in the event log.
    pub whea: Mutex<crate::whea::Watch>,
    pub new_apps: Mutex<crate::newapps::NewApps>,
    /// Other programs driving the same lights or fans.
    pub conflicts: Mutex<crate::rivals::Conflicts>,
    /// Stopped fans, critical heat and a pending shutdown.
    pub guard: Mutex<crate::guard::Guard>,
    /// A fan being tried out.
    pub fan_test: Mutex<crate::fantest::FanTests>,
    pub turbo: Mutex<crate::turbo::Turbo>,
    pub brightness: crate::brightness::Brightness,
}

impl AppState {
    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }
    pub fn save_settings(&self) -> Result<(), String> {
        save_json_backed(&self.settings_path(), &*self.settings.lock().unwrap())
    }
    pub fn save_curves(&self) -> Result<(), String> {
        save_json_backed(&self.data_dir.join("fan_curves.json"), &*self.fan_curves.lock().unwrap())
    }
    pub fn load_curves(data_dir: &std::path::Path) -> Vec<FanCurve> {
        load_json(&data_dir.join("fan_curves.json")).unwrap_or_default()
    }
    pub fn game(&self, id: &str) -> Result<Game, String> {
        self.games
            .lock()
            .unwrap()
            .iter()
            .find(|g| g.id == id)
            .cloned()
            .ok_or_else(|| format!("Oyun bulunamadı: {id}"))
    }
}

fn turkish() -> String {
    "tr".into()
}

/// Which widgets the telemetry panel shows, in order, and how big (grid cells).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelLayout {
    pub columns: u8,
    pub widgets: Vec<PanelWidget>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PanelWidget {
    pub id: String,
    pub w: u8,
    pub h: u8,
}

pub const PANEL_WIDGETS: [&str; 10] = ["fps", "cpu", "gpu", "memory", "temps", "power", "fans", "cores", "network", "clock"];

impl Default for PanelLayout {
    fn default() -> Self {
        let w = |id: &str, w: u8| PanelWidget { id: id.into(), w, h: 1 };
        Self {
            columns: 3,
            widgets: vec![w("fps", 1), w("cpu", 1), w("gpu", 1), w("memory", 1), w("temps", 1), w("power", 1), w("fans", 1), w("cores", 2)],
        }
    }
}

impl PanelLayout {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=6).contains(&self.columns) {
            return Err("Sütun sayısı 1–6 olmalı".into());
        }
        if self.widgets.is_empty() {
            return Err("Panelde en az bir bileşen olmalı".into());
        }
        let mut seen = std::collections::HashSet::new();
        for w in &self.widgets {
            if !PANEL_WIDGETS.contains(&w.id.as_str()) {
                return Err(format!("Bilinmeyen panel bileşeni: {}", w.id));
            }
            if !seen.insert(&w.id) {
                return Err(format!("Bileşen iki kez eklenmiş: {}", w.id));
            }
            if !(1..=6).contains(&w.w) || !(1..=4).contains(&w.h) {
                return Err("Bileşen boyutu geçersiz".into());
            }
        }
        Ok(())
    }
}
