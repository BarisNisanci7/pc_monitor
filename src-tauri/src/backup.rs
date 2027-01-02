//! Settings backup: everything the user set up in one file, to carry to another computer or
//! put back after a reinstall. What belongs to one machine or needs a decision on the spot
//! (autostart, administrator bridge, experimental EC control, Wi-Fi details) never comes
//! from a file.

use crate::games::Game;
use crate::hardware::HardwareProfile;
use crate::state::{FanCurve, Settings};
use serde::{Deserialize, Serialize};
use std::path::Path;

const APP: &str = "pc-monitor";
const FORMAT: u32 = 1;
const MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    General,
    Fans,
    Lights,
    Keys,
    Network,
    Display,
    Games,
}

/// Enough to tell whether the file comes from this computer, without naming it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Machine {
    board: String,
    cpu: String,
}

impl Machine {
    pub fn of(hw: &HardwareProfile) -> Self {
        Self { board: format!("{} {}", hw.board_vendor, hw.board_model).trim().to_string(), cpu: hw.cpu.brand.trim().to_string() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    app: String,
    format: u32,
    pub version: String,
    pub created_at: u64,
    pub machine: Machine,
    pub settings: Settings,
    #[serde(default)]
    pub fan_curves: Vec<FanCurve>,
    #[serde(default)]
    pub games: Vec<Game>,
}

/// What the user sees before restoring.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub version: String,
    pub created_at: u64,
    pub same_machine: bool,
    pub cpu: String,
    pub fan_curves: usize,
    pub net_rules: usize,
    pub macros: usize,
    pub games: usize,
}

impl Backup {
    pub fn new(settings: Settings, fan_curves: Vec<FanCurve>, games: &[Game], machine: Machine, now: u64) -> Self {
        let games = games.iter().filter(|g| g.source == "manual").map(|g| Game { running: false, ..g.clone() }).collect();
        Self { app: APP.into(), format: FORMAT, version: env!("CARGO_PKG_VERSION").into(), created_at: now, machine, settings, fan_curves, games }
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("Yedek yazılamadı: {e}"))
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let not_ours = || "Bu dosya bir PC Monitor yedeği değil".to_string();
        let size = std::fs::metadata(path).map_err(|e| format!("Yedek okunamadı: {e}"))?.len();
        if size > MAX_BYTES {
            return Err(not_ours());
        }
        let text = std::fs::read_to_string(path).map_err(|_| not_ours())?;
        let raw: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| not_ours())?;
        if raw["app"] != APP {
            return Err(not_ours());
        }
        if raw["format"].as_u64().unwrap_or(0) > FORMAT as u64 {
            return Err("Bu yedek daha yeni bir PC Monitor sürümüyle alınmış. Önce uygulamayı güncelleyin.".into());
        }
        let b: Self = serde_json::from_value(raw).map_err(|_| "Yedek dosyası bozuk".to_string())?;
        for c in &b.fan_curves {
            let sane = |(t, p): &(f32, f32)| (0.0..=150.0).contains(t) && (0.0..=100.0).contains(p);
            if c.control_id.is_empty() || c.control_id.contains(char::is_whitespace) || c.points.len() < 2 || !c.points.iter().all(sane) {
                return Err("Yedek dosyası bozuk".into());
            }
        }
        Ok(b)
    }

    pub fn preview(&self, here: &Machine) -> Preview {
        Preview {
            version: self.version.clone(),
            created_at: self.created_at,
            same_machine: self.machine == *here,
            cpu: self.machine.cpu.clone(),
            fan_curves: self.fan_curves.len(),
            net_rules: self.settings.net_rules.len(),
            macros: self.settings.keys.macros.len() + self.settings.keys.remaps.len(),
            games: self.games.len(),
        }
    }

    /// `current` with the chosen parts taken from the backup.
    pub fn apply_to(&self, current: &Settings, parts: &[Section], here: &Machine) -> Settings {
        let from = self.settings.clone();
        let same = self.machine == *here;
        let mut s = current.clone();
        if parts.contains(&Section::General) {
            s.auto_optimize = from.auto_optimize;
            s.game_priority = from.game_priority;
            s.background_apps = from.background_apps;
            s.background_priority = from.background_priority;
            s.minimize_to_tray = from.minimize_to_tray;
            s.start_bridge_on_launch = from.start_bridge_on_launch;
            s.benchmark_hotkey = from.benchmark_hotkey;
            s.shortcuts = from.shortcuts;
            s.benchmark_seconds = from.benchmark_seconds;
            s.temp_alert_cpu_c = from.temp_alert_cpu_c;
            s.temp_alert_gpu_c = from.temp_alert_gpu_c;
            s.throttle_alert = from.throttle_alert;
            s.game_summary_alert = from.game_summary_alert;
            s.cooling_alert = from.cooling_alert;
            s.new_app_alert = from.new_app_alert;
            s.hardware_alert = from.hardware_alert;
            s.check_updates = from.check_updates;
            s.sensor_log = from.sensor_log;
            s.load_history = from.load_history;
            s.language = from.language;
            s.block_win_key_in_game = from.block_win_key_in_game;
            s.mute_notifications_in_game = from.mute_notifications_in_game;
            s.ignored_rivals = from.ignored_rivals;
            // Core layout, power plans and refresh rates differ from computer to computer.
            if same {
                s.pin_game_to_preferred = from.pin_game_to_preferred;
                s.pin_background = from.pin_background;
                s.power_plan_on_game = from.power_plan_on_game;
                s.power_source = from.power_source;
            }
        }
        for id in crate::quickprofile::IDS {
            let (Some(to), Some(theirs)) = (s.quick_profiles.get_mut(id), from.quick_profiles.get(id)) else { continue };
            if parts.contains(&Section::Fans) {
                to.fan_preset = theirs.fan_preset.clone();
            }
            if parts.contains(&Section::Lights) {
                to.rgb = theirs.rgb.clone();
            }
            if parts.contains(&Section::General) && same {
                to.power_plan = theirs.power_plan.clone();
            }
            if parts.contains(&Section::Display) && same {
                to.brightness = theirs.brightness.clone();
            }
        }
        if parts.contains(&Section::Fans) {
            s.fan_preset = from.fan_preset;
            s.game_fan_preset = from.game_fan_preset;
            s.guard = from.guard;
            s.fan_night = from.fan_night;
            s.fan_info = from.fan_info;
        }
        if parts.contains(&Section::Lights) {
            s.rgb = from.rgb;
            s.light_schedule = from.light_schedule;
        }
        if parts.contains(&Section::Keys) {
            s.keys = from.keys;
        }
        if parts.contains(&Section::Network) {
            s.net_rules = from.net_rules;
            s.ping_host = from.ping_host;
        }
        if parts.contains(&Section::Display) {
            s.overlay = from.overlay;
            s.panel_layout = from.panel_layout;
            s.display_color_mode = from.display_color_mode;
        }
        if parts.contains(&Section::Games) {
            s.game_looks = from.game_looks;
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(cpu: &str) -> Machine {
        Machine { board: "Board".into(), cpu: cpu.into() }
    }

    fn file(name: &str, text: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("pcm-backup-{name}-{}.json", std::process::id()));
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn chosen_parts_come_back_and_the_rest_stays() {
        let mut from = Settings::default();
        from.language = "tr".into();
        from.fan_preset = "silent".into();
        from.ping_host = "9.9.9.9".into();
        from.pin_background = true;
        from.guard.cpu_c = 90.0;
        from.fan_night.max_percent = 40;
        from.fan_info.insert("a/1".into(), crate::fantest::FanInfo { name: "Ön fan".into(), ..Default::default() });
        from.quick_profiles.silent = crate::quickprofile::Profile {
            fan_preset: "max".into(),
            power_plan: "their-plan".into(),
            rgb: Some(crate::state::RgbConfig { mode: "off".into(), r: 0, g: 0, b: 0, brightness: 0, temp_stops: None, speed: 3 }),
            brightness: [("one".to_string(), 30)].into(),
        };
        from.shortcuts.turbo = "Ctrl+Alt+K".into();
        from.hardware_alert = false;
        // Never taken from a file.
        from.lights_off = true;
        from.ec_fan_control = true;
        from.autostart = true;
        from.wifi_details = true;
        let curve = FanCurve { control_id: "a/1".into(), enabled: true, source_sensor_id: "s".into(), points: vec![(30.0, 20.0), (80.0, 100.0)], hysteresis_c: 2.0, last_temp: None, last_percent: None, smoother: Default::default() };
        let path = file("ok", "");
        Backup::new(from, vec![curve], &[], machine("X"), 5).write(&path).unwrap();
        let b = Backup::read(&path).unwrap();
        assert_eq!(b.fan_curves[0].points.len(), 2);
        assert!(b.preview(&machine("X")).same_machine && !b.preview(&machine("Y")).same_machine);

        let now = Settings::default();
        let s = b.apply_to(&now, &[Section::General, Section::Network], &machine("X"));
        assert_eq!((s.language.as_str(), s.ping_host.as_str(), s.pin_background), ("tr", "9.9.9.9", true));
        assert!(!s.hardware_alert && now.hardware_alert);
        assert_eq!(s.fan_preset, now.fan_preset, "fans were not chosen");
        assert!(!s.ec_fan_control && !s.autostart && !s.wifi_details);
        assert_eq!(b.apply_to(&now, &[Section::Fans], &machine("X")).guard.cpu_c, 90.0);
        assert_eq!(s.guard, now.guard, "the cooling guard belongs to the fans");
        assert_eq!(b.apply_to(&now, &[Section::Fans], &machine("X")).fan_night.max_percent, 40);
        assert_eq!(s.fan_night, now.fan_night);
        assert_eq!(b.apply_to(&now, &[Section::Fans], &machine("X")).fan_info["a/1"].name, "Ön fan");
        let general = b.apply_to(&now, &[Section::General, Section::Lights], &machine("Y"));
        assert_eq!((general.shortcuts.turbo.as_str(), general.lights_off), ("Ctrl+Alt+K", false));
        // A one-click profile comes in its parts; the power plan only on the same computer.
        let usual = crate::quickprofile::Profiles::default().silent;
        let theirs = b.settings.quick_profiles.silent.clone();
        let silent = |part, here: &str| b.apply_to(&now, &[part], &machine(here)).quick_profiles.silent;
        assert_eq!(silent(Section::Fans, "Y"), crate::quickprofile::Profile { fan_preset: "max".into(), ..usual.clone() });
        assert_eq!(silent(Section::Lights, "Y"), crate::quickprofile::Profile { rgb: theirs.rgb.clone(), ..usual.clone() });
        assert_eq!(silent(Section::General, "X"), crate::quickprofile::Profile { power_plan: "their-plan".into(), ..usual.clone() });
        assert_eq!(silent(Section::General, "Y"), usual);
        assert_eq!(silent(Section::Display, "X"), crate::quickprofile::Profile { brightness: theirs.brightness.clone(), ..usual.clone() });
        assert_eq!(silent(Section::Display, "Y"), usual, "another computer's monitors");
        assert!(s.fan_info.is_empty());
        assert!(!b.apply_to(&now, &[Section::General], &machine("Y")).pin_background, "another computer's cores");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn other_files_are_refused() {
        let ok = serde_json::to_value(Backup::new(Settings::default(), vec![], &[], machine("X"), 5)).unwrap();
        let with = |k: &str, v: serde_json::Value| {
            let mut b = ok.clone();
            b[k] = v;
            b.to_string()
        };
        let curve = |points: serde_json::Value| serde_json::json!([{ "controlId": "a", "enabled": true, "sourceSensorId": "s", "points": points }]);
        for (name, text, good) in [
            ("same", ok.to_string(), true),
            ("text", "hello".into(), false),
            ("other", r#"{"a":1}"#.into(), false),
            ("newer", with("format", 2.into()), false),
            ("curve", with("fanCurves", curve(serde_json::json!([[30, 20], [80, 100]]))), true),
            ("hot", with("fanCurves", curve(serde_json::json!([[30, 20], [80, 400]]))), false),
        ] {
            let p = file(name, &text);
            assert_eq!(Backup::read(&p).is_ok(), good, "{name}");
            let _ = std::fs::remove_file(p);
        }
    }
}
