//! What the global shortcuts and the tray menu do: next profile, turbo cooling, lights off.

use crate::quickprofile::IDS;
use crate::state::{AppState, Settings};
use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::Shortcut;

/// Key combinations such as "Ctrl+Alt+P"; empty = none. None is set at first: a global
/// shortcut takes the keys away from every other program.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Shortcuts {
    pub next_profile: String,
    pub turbo: String,
    pub lights: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Benchmark,
    Overlay,
    NextProfile,
    Turbo,
    Lights,
}

/// Every shortcut the app may own, in the order in which they win when two are the same.
pub fn all(s: &Settings) -> [(Action, &str); 5] {
    [
        (Action::Overlay, s.overlay.hotkey.trim()),
        (Action::Benchmark, s.benchmark_hotkey.trim()),
        (Action::NextProfile, s.shortcuts.next_profile.trim()),
        (Action::Turbo, s.shortcuts.turbo.trim()),
        (Action::Lights, s.shortcuts.lights.trim()),
    ]
}

fn parse(keys: &str) -> Option<Shortcut> {
    keys.parse().ok()
}

pub fn action_for(s: &Settings, pressed: &Shortcut) -> Option<Action> {
    all(s).into_iter().find(|(_, keys)| parse(keys).as_ref() == Some(pressed)).map(|(action, _)| action)
}

pub fn validate(s: &Settings) -> Result<(), String> {
    let mut taken = Vec::new();
    for (action, keys) in all(s).into_iter().filter(|(_, keys)| !keys.is_empty()) {
        let key = parse(keys);
        // The first two could always be anything; settings with such keys must stay usable.
        if !matches!(action, Action::Benchmark | Action::Overlay) {
            if key.is_none() {
                return Err(format!("Bu tuşlar kısayol olamaz: {keys}"));
            }
            if taken.contains(&key) {
                return Err(format!("Bu kısayol başka bir iş için kullanılıyor: {keys}"));
            }
        }
        taken.push(key);
    }
    Ok(())
}

/// Silent → Balanced → Performance → Silent, from the one chosen last.
pub fn next_profile(chosen: &str) -> &'static str {
    IDS.iter().position(|id| *id == chosen).map_or(IDS[0], |i| IDS[(i + 1) % IDS.len()])
}

/// Turns the lights off, or gives them back what they showed; true = off now.
pub fn toggle_lights(state: &AppState) -> Result<bool, String> {
    if !state.bridge.is_running() {
        return Err("Sensör köprüsü çalışmıyor".into());
    }
    let off = {
        let mut s = state.settings.lock().unwrap();
        match s.rgb.as_ref().map(|c| c.mode.as_str()) {
            _ if s.lights_off => {}
            None => return Err("Önce Aydınlatma sayfasından bir ışık seçin".into()),
            Some("off") => return Err("Işıklar zaten kapalı; açmak için Aydınlatma sayfasından bir ışık seçin".into()),
            Some(_) => {}
        }
        s.lights_off = !s.lights_off;
        s.lights_off
    };
    state.save_settings()?;
    Ok(off)
}

/// What a notification says after a shortcut or a click in the tray menu, when nothing else shows it.
pub fn profile_message(id: &str, waits: bool, en: bool) -> String {
    let name = match (id, en) {
        ("silent", false) => "Sessiz",
        ("balanced", false) => "Dengeli",
        ("performance", false) => "Performans",
        ("silent", true) => "Silent",
        ("balanced", true) => "Balanced",
        ("performance", true) => "Performance",
        _ => id,
    };
    match (waits, en) {
        (false, false) => format!("Hızlı profil: {name}"),
        (false, true) => format!("Quick profile: {name}"),
        (true, false) => format!("Hızlı profil: {name}. Oyunun kendi ayarı geçerli; kalanı oyun bitince değişecek."),
        (true, true) => format!("Quick profile: {name}. The game's own setting is in use; the rest changes when the game ends."),
    }
}

pub fn turbo_message(on: bool, en: bool) -> &'static str {
    match (on, en) {
        (true, false) => "Turbo soğutma: bütün fanlar 2 dakika tam hızda.",
        (true, true) => "Turbo cooling: every fan at full speed for 2 minutes.",
        (false, false) => "Turbo soğutma bitti, fanlar önceki ayarına dönüyor.",
        (false, true) => "Turbo cooling ended, the fans go back to their usual setting.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(next_profile: &str, turbo: &str, lights: &str) -> Settings {
        let shortcuts = Shortcuts { next_profile: next_profile.into(), turbo: turbo.into(), lights: lights.into() };
        Settings { shortcuts, ..Default::default() }
    }

    #[test]
    fn each_shortcut_does_its_own_thing() {
        let s = with("Ctrl+Alt+P", "Ctrl+Shift+F9", "F10");
        let pressed = |keys: &str| action_for(&s, &keys.parse().unwrap());
        assert_eq!(pressed("ctrl+alt+p"), Some(Action::NextProfile));
        assert_eq!(pressed("Shift+Ctrl+F9"), Some(Action::Turbo));
        assert_eq!(pressed("F10"), Some(Action::Lights));
        assert_eq!(pressed("Ctrl+Alt+B"), Some(Action::Benchmark));
        assert_eq!(pressed("Ctrl+Alt+O"), Some(Action::Overlay));
        assert_eq!(pressed("Ctrl+Alt+X"), None);
    }

    #[test]
    fn one_shortcut_cannot_do_two_things() {
        assert_eq!(validate(&with("", "", "")), Ok(()));
        assert_eq!(validate(&with("Ctrl+Alt+P", "Ctrl+Alt+K", "")), Ok(()));
        assert_eq!(validate(&with("Ctrl+Alt+P", "alt+ctrl+p", "")), Err("Bu kısayol başka bir iş için kullanılıyor: alt+ctrl+p".into()));
        assert_eq!(validate(&with("", "Ctrl+Alt+B", "")), Err("Bu kısayol başka bir iş için kullanılıyor: Ctrl+Alt+B".into()));
        assert_eq!(validate(&with("", "", "Ctrl+Alt+₺")), Err("Bu tuşlar kısayol olamaz: Ctrl+Alt+₺".into()));
        // Settings from before this check may have the same key for the first two.
        let old = Settings { benchmark_hotkey: "Ctrl+Alt+O".into(), ..with("F8", "", "") };
        assert_eq!(validate(&old), Ok(()));
    }

    #[test]
    fn notifications_say_what_was_switched_in_both_languages() {
        assert_eq!(profile_message("silent", false, false), "Hızlı profil: Sessiz");
        assert_eq!(profile_message("performance", false, true), "Quick profile: Performance");
        assert_eq!(profile_message("balanced", true, false), "Hızlı profil: Dengeli. Oyunun kendi ayarı geçerli; kalanı oyun bitince değişecek.");
        assert_eq!(profile_message("balanced", true, true), "Quick profile: Balanced. The game's own setting is in use; the rest changes when the game ends.");
        assert!(turbo_message(true, false).contains("2 dakika") && turbo_message(true, true).contains("2 minutes"));
        assert_ne!(turbo_message(false, false), turbo_message(true, false));
    }

    #[test]
    fn profiles_take_turns() {
        assert_eq!(next_profile(""), "silent");
        assert_eq!(next_profile("silent"), "balanced");
        assert_eq!(next_profile("balanced"), "performance");
        assert_eq!(next_profile("performance"), "silent");
    }
}
