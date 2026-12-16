use crate::benchmark::Run;
use crate::bridge::Bridge;
use crate::games::Game;
use crate::hardware::HardwareProfile;
use crate::optimizer::Optimizer;
use crate::telemetry::{FanSmoother, TelemetrySample};
use crate::util::{load_json, save_json};
use crate::winproc;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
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
    /// Notify once per game session when the CPU stays throttled (power, current or heat).
    pub throttle_alert: bool,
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
            throttle_alert: true,
        }
    }
}

impl Settings {
    /// First-run defaults tuned to the detected hardware.
    pub fn for_hardware(hw: &HardwareProfile) -> Self {
        let mut s = Self::default();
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
}

impl AppState {
    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }
    pub fn save_settings(&self) -> Result<(), String> {
        save_json(&self.settings_path(), &*self.settings.lock().unwrap())
    }
    pub fn save_curves(&self) -> Result<(), String> {
        save_json(&self.data_dir.join("fan_curves.json"), &*self.fan_curves.lock().unwrap())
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
