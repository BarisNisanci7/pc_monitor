//! Quiet hours for the fans: the most the app itself runs them at during set hours.
//! The cooling guard always goes over it, and without the guard there is no limit at all.

use crate::guard::GuardConfig;
use crate::lightsched::{check_hours, in_hours};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NightLimit {
    pub enabled: bool,
    /// "HH:MM", local time. The window may cross midnight (23:00 → 07:00).
    pub from: String,
    pub to: String,
    pub max_percent: u32,
}

impl Default for NightLimit {
    fn default() -> Self {
        Self { enabled: false, from: "23:00".into(), to: "07:00".into(), max_percent: 50 }
    }
}

/// The presets never go below this either.
const LOWEST: u32 = 30;
const HIGHEST: u32 = 90;

pub fn validate(n: &NightLimit) -> Result<(), String> {
    if !(LOWEST..=HIGHEST).contains(&n.max_percent) {
        return Err("Gece fan sınırı %30 ile %90 arasında olmalı".into());
    }
    if n.enabled {
        check_hours(&n.from, &n.to)?;
    }
    Ok(())
}

/// The limit in force at `minute` (after midnight), if there is one.
pub fn limit_at(n: &NightLimit, guard: &GuardConfig, minute: u32) -> Option<f32> {
    let guarded = guard.boost && guard.cpu_c > 0.0 && guard.gpu_c > 0.0;
    (n.enabled && guarded && in_hours(minute, &n.from, &n.to)).then(|| n.max_percent.clamp(LOWEST, 100) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> NightLimit {
        NightLimit { enabled: true, ..Default::default() }
    }

    #[test]
    fn the_limit_holds_during_the_set_hours_only() {
        let g = GuardConfig::default();
        let at = |h: u32, m: u32| limit_at(&on(), &g, h * 60 + m);
        assert_eq!([at(22, 59), at(23, 0), at(3, 0), at(6, 59), at(7, 0)], [None, Some(50.0), Some(50.0), Some(50.0), None]);
        assert_eq!(limit_at(&NightLimit::default(), &g, 0), None, "off until it is switched on");
    }

    #[test]
    fn there_is_no_limit_without_the_guard_that_can_go_over_it() {
        let g = GuardConfig::default();
        assert!(limit_at(&on(), &g, 0).is_some());
        assert_eq!(limit_at(&on(), &GuardConfig { boost: false, ..g.clone() }, 0), None);
        assert_eq!(limit_at(&on(), &GuardConfig { cpu_c: 0.0, ..g.clone() }, 0), None);
        assert_eq!(limit_at(&on(), &GuardConfig { gpu_c: 0.0, ..g }, 0), None);
    }

    #[test]
    fn a_hand_edited_file_cannot_stop_the_fans() {
        assert_eq!(limit_at(&NightLimit { max_percent: 0, ..on() }, &GuardConfig::default(), 0), Some(30.0));
        assert_eq!(limit_at(&NightLimit { from: "x".into(), ..on() }, &GuardConfig::default(), 0), None);
    }

    #[test]
    fn unusable_hours_and_percentages_are_refused() {
        assert!(validate(&on()).is_ok());
        for bad in [
            NightLimit { from: "25:00".into(), ..on() },
            NightLimit { to: "23:00".into(), ..on() },
            NightLimit { max_percent: 29, ..on() },
            NightLimit { max_percent: 100, ..on() },
        ] {
            assert!(validate(&bad).is_err(), "{bad:?}");
        }
    }
}
