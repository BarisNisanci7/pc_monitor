//! One-click profiles: fan preset, power plan, lighting and monitor brightness changed together.
//!
//! Who wins: while a game runs, the game's own settings; a profile chosen meanwhile takes over
//! when it ends. Otherwise the last change does, be it a profile, a change by hand or the plug
//! (powersource.rs). So no part is locked, and a profile only counts as active while everything
//! it asks for is still set.

use crate::automation;
use crate::brightness::Levels;
use crate::state::{AppState, RgbConfig, Settings};
use crate::winproc::{PLAN_BALANCED, PLAN_HIGH_PERFORMANCE};
use serde::{Deserialize, Serialize};

/// Brightness this close counts as unchanged: a monitor may round to steps of its own.
const SAME: u8 = 2;

pub const IDS: [&str; 3] = ["silent", "balanced", "performance"];

/// What one profile sets; "none" / None = leave alone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub fan_preset: String,
    pub power_plan: String,
    pub rgb: Option<RgbConfig>,
    /// Percent by monitor; empty = leave alone. A monitor that is not connected is skipped.
    pub brightness: Levels,
}

impl Default for Profile {
    fn default() -> Self {
        Self { fan_preset: "none".into(), power_plan: "none".into(), rgb: None, brightness: Levels::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Profiles {
    /// The one chosen last; empty = none yet.
    pub chosen: String,
    pub silent: Profile,
    pub balanced: Profile,
    pub performance: Profile,
}

impl Default for Profiles {
    fn default() -> Self {
        let of = |fans: &str, plan: &str| Profile { fan_preset: fans.into(), power_plan: plan.into(), rgb: None, brightness: Levels::new() };
        Self {
            chosen: String::new(),
            silent: of("silent", PLAN_BALANCED),
            balanced: of("balanced", PLAN_BALANCED),
            performance: of("performance", PLAN_HIGH_PERFORMANCE),
        }
    }
}

impl Profiles {
    pub fn get(&self, id: &str) -> Option<&Profile> {
        match id {
            "silent" => Some(&self.silent),
            "balanced" => Some(&self.balanced),
            "performance" => Some(&self.performance),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Profile> {
        match id {
            "silent" => Some(&mut self.silent),
            "balanced" => Some(&mut self.balanced),
            "performance" => Some(&mut self.performance),
            _ => None,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub active: Option<String>,
    /// Parts of the active profile that wait for the running game to end: "fans", "plan", "lights".
    pub waiting: Vec<&'static str>,
}

pub fn validate(p: &Profiles) -> Result<(), String> {
    if let Some(percent) = [&p.silent, &p.balanced, &p.performance].iter().flat_map(|p| p.brightness.values()).find(|v| **v > 100) {
        return Err(format!("Geçersiz parlaklık: %{percent}"));
    }
    for preset in [&p.silent, &p.balanced, &p.performance].map(|p| &p.fan_preset) {
        if preset != "none" && !automation::is_preset(preset) {
            return Err(format!("Geçersiz fan profili: {preset}"));
        }
    }
    Ok(())
}

/// The plan a profile asks for, if this computer has it (many laptops only have "Balanced").
fn plan_of<'a>(p: &'a Profile, available: &[String]) -> Option<&'a str> {
    available.contains(&p.power_plan).then_some(p.power_plan.as_str())
}

/// `usual`: the power plan outside the game; `available`: the plans this computer has;
/// `levels`: the brightness of the monitors, as far as it is known.
pub fn view(s: &Settings, game: Option<&str>, usual: Option<&str>, available: &[String], levels: &Levels) -> View {
    let id = &s.quick_profiles.chosen;
    let Some(p) = s.quick_profiles.get(id) else { return View::default() };
    let plan = plan_of(p, available);
    let fans_set = p.fan_preset != "none";
    let holds = (!fans_set || p.fan_preset == s.fan_preset)
        && (plan.is_none() || plan == usual)
        && p.brightness.iter().all(|(key, wanted)| levels.get(key).is_none_or(|now| now.abs_diff(*wanted) <= SAME))
        && p.rgb.as_ref().is_none_or(|light| s.rgb.as_ref() == Some(light) && (!s.lights_off || light.mode == "off"));
    if !holds {
        return View::default();
    }
    let mut waiting = Vec::new();
    if let Some(game) = game {
        let look = s.game_looks.get(game);
        if fans_set && automation::effective_fan_preset(s, true, look) != p.fan_preset {
            waiting.push("fans");
        }
        if plan.is_some_and(|plan| s.power_plan_on_game != "none" && s.power_plan_on_game != plan) {
            waiting.push("plan");
        }
        if p.rgb.is_some() && look.is_some_and(|l| l.rgb.is_some() && l.rgb != p.rgb) {
            waiting.push("lights");
        }
    }
    View { active: Some(id.clone()), waiting }
}

/// Switches to a profile. `set_plan` puts a power plan to use right away.
pub fn choose(state: &AppState, id: &str, available: &[String], set_plan: impl FnOnce(&str) -> Result<(), String>) -> Result<(), String> {
    let (plan, game_plan_set, brightness) = {
        let mut s = state.settings.lock().unwrap();
        let p = s.quick_profiles.get(id).cloned().ok_or_else(|| format!("Bilinmeyen profil: {id}"))?;
        s.quick_profiles.chosen = id.to_string();
        // The telemetry loop takes the fans and the lights from the settings.
        if p.fan_preset != "none" {
            s.fan_preset = p.fan_preset.clone();
        }
        if p.rgb.is_some() {
            s.rgb = p.rgb.clone();
            s.lights_off = false;
        }
        (plan_of(&p, available).map(str::to_string), s.power_plan_on_game != "none", p.brightness)
    };
    state.save_settings()?;
    // No game sets the brightness, so there is nothing to wait for.
    state.brightness.wish(&brightness);
    match plan {
        Some(plan) if !state.optimizer.lock().unwrap().defer_power_plan(&plan, game_plan_set, &state.data_dir) => set_plan(&plan),
        _ => Ok(()),
    }
}

/// Stores what a profile sets. The active one is put to use again, so its buttons act at once.
pub fn edit(
    state: &AppState,
    id: &str,
    profile: Profile,
    in_use: Option<String>,
    available: &[String],
    set_plan: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let usual = state.optimizer.lock().unwrap().usual_power_plan(in_use);
    let levels = state.brightness.levels();
    let was_active = {
        let mut s = state.settings.lock().unwrap();
        let mut changed = s.quick_profiles.clone();
        *changed.get_mut(id).ok_or_else(|| format!("Bilinmeyen profil: {id}"))? = profile;
        validate(&changed)?;
        let was_active = view(&s, None, usual.as_deref(), available, &levels).active.as_deref() == Some(id);
        s.quick_profiles = changed;
        was_active
    };
    if was_active {
        choose(state, id, available, set_plan)
    } else {
        state.save_settings()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::GameLook;

    fn light(mode: &str) -> RgbConfig {
        RgbConfig { mode: mode.into(), r: 1, g: 2, b: 3, brightness: 2, temp_stops: None, speed: 3 }
    }

    fn plans() -> Vec<String> {
        vec![PLAN_BALANCED.into(), PLAN_HIGH_PERFORMANCE.into()]
    }

    /// Settings as they stand right after "performance" was chosen.
    fn on_performance() -> Settings {
        let mut s = Settings { fan_preset: "performance".into(), rgb: Some(light("static")), ..Default::default() };
        s.quick_profiles.chosen = "performance".into();
        s.quick_profiles.performance.rgb = Some(light("static"));
        s
    }

    fn active(s: &Settings, plan: &str) -> Option<String> {
        view(s, None, Some(plan), &plans(), &Levels::new()).active
    }

    #[test]
    fn a_profile_is_active_only_while_everything_it_set_still_holds() {
        let s = on_performance();
        assert_eq!(active(&s, PLAN_HIGH_PERFORMANCE).as_deref(), Some("performance"));
        assert_eq!(active(&s, PLAN_BALANCED), None, "the power plan was changed");
        let fans = Settings { fan_preset: "max".into(), ..s.clone() };
        assert_eq!(active(&fans, PLAN_HIGH_PERFORMANCE), None, "the fans were changed");
        let lights = Settings { rgb: Some(light("off")), ..s.clone() };
        assert_eq!(active(&lights, PLAN_HIGH_PERFORMANCE), None, "the lights were changed");
        let mut off = Settings { lights_off: true, ..s.clone() };
        assert_eq!(active(&off, PLAN_HIGH_PERFORMANCE), None, "the lights were switched off");
        off.quick_profiles.performance.rgb = None;
        assert_eq!(active(&off, PLAN_HIGH_PERFORMANCE).as_deref(), Some("performance"), "not its business");
    }

    #[test]
    fn brightness_counts_for_the_monitors_that_are_there() {
        let mut s = on_performance();
        s.quick_profiles.performance.brightness = [("one".to_string(), 80), ("two".to_string(), 40)].into();
        let holds = |levels: &[(&str, u8)]| {
            let levels = levels.iter().map(|(k, v)| (k.to_string(), *v)).collect();
            view(&s, None, Some(PLAN_HIGH_PERFORMANCE), &plans(), &levels).active.is_some()
        };
        assert!(holds(&[("one", 80), ("two", 40), ("three", 10)]));
        assert!(!holds(&[("one", 80), ("two", 60)]), "changed with the slider");
        assert!(holds(&[("one", 80)]), "the second one is not connected");
        assert!(holds(&[]), "not read yet");
        assert!(holds(&[("one", 78)]), "the monitor's own steps");
    }

    #[test]
    fn brightness_above_full_is_refused() {
        let mut p = Profiles::default();
        p.silent.brightness.insert("one".into(), 100);
        assert_eq!(validate(&p), Ok(()));
        p.silent.brightness.insert("one".into(), 101);
        assert!(validate(&p).is_err());
    }

    #[test]
    fn parts_a_profile_leaves_alone_do_not_matter() {
        let mut s = on_performance();
        s.quick_profiles.performance = Profile::default();
        s.fan_preset = "auto".into();
        s.rgb = None;
        assert_eq!(active(&s, PLAN_BALANCED).as_deref(), Some("performance"));
    }

    #[test]
    fn a_power_plan_this_computer_does_not_have_is_left_out() {
        let s = on_performance();
        let v = view(&s, None, Some(PLAN_BALANCED), &[PLAN_BALANCED.to_string()], &Levels::new());
        assert_eq!(v.active.as_deref(), Some("performance"));
    }

    #[test]
    fn of_two_equal_profiles_the_chosen_one_is_active() {
        let mut s = on_performance();
        s.quick_profiles.silent = s.quick_profiles.performance.clone();
        assert_eq!(active(&s, PLAN_HIGH_PERFORMANCE).as_deref(), Some("performance"));
        s.quick_profiles.chosen = String::new();
        assert_eq!(active(&s, PLAN_HIGH_PERFORMANCE), None, "nothing was chosen");
    }

    #[test]
    fn what_the_game_sets_itself_waits_for_its_end() {
        let mut s = on_performance();
        let waiting = |s: &Settings, game| view(s, game, Some(PLAN_HIGH_PERFORMANCE), &plans(), &Levels::new()).waiting;
        assert!(waiting(&s, Some("g")).is_empty(), "the game changes nothing");
        s.game_fan_preset = "max".into();
        s.power_plan_on_game = PLAN_BALANCED.into();
        s.game_looks.insert("g".into(), GameLook { fan_preset: "none".into(), rgb: Some(light("off")) });
        assert_eq!(waiting(&s, Some("g")), ["fans", "plan", "lights"]);
        assert_eq!(waiting(&s, Some("other")), ["fans", "plan"]);
        assert!(waiting(&s, None).is_empty(), "no game");
        // The game wants the very same: nothing is held back.
        s.game_fan_preset = "performance".into();
        s.power_plan_on_game = PLAN_HIGH_PERFORMANCE.into();
        assert!(waiting(&s, Some("other")).is_empty());
    }

    #[test]
    fn unknown_fan_presets_are_refused() {
        let mut p = Profiles::default();
        assert_eq!(validate(&p), Ok(()));
        p.silent.fan_preset = "none".into();
        p.balanced.fan_preset = "custom".into();
        assert_eq!(validate(&p), Ok(()));
        p.silent.fan_preset = "turbo".into();
        assert_eq!(validate(&p), Err("Geçersiz fan profili: turbo".into()));
    }

    #[test]
    fn settings_from_before_profiles_get_the_usual_three() {
        let s: Settings = serde_json::from_str(r#"{"autoOptimize":false}"#).unwrap();
        assert_eq!(s.quick_profiles, Profiles::default());
        assert!(IDS.iter().all(|id| s.quick_profiles.get(id).is_some_and(|p| p.fan_preset == *id && p.rgb.is_none())));
    }
}
