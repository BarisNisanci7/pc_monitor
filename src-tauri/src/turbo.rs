//! Turbo cooling: every fan at full speed for two minutes, at the user's word (tray, shortcut
//! or button). automation.rs drives the fans and gives them back afterwards.

use crate::state::AppState;

pub const SECONDS: u32 = 120;

#[derive(Default)]
pub struct Turbo {
    left: u32,
}

impl Turbo {
    /// Seconds to go; None = off.
    pub fn left(&self) -> Option<u32> {
        (self.left > 0).then_some(self.left)
    }

    /// Called once a second: whether the fans belong at full speed during this one.
    pub fn tick(&mut self) -> bool {
        let on = self.left > 0;
        self.left = self.left.saturating_sub(1);
        on
    }
}

/// Starts it, or ends it early; true = started.
pub fn toggle(state: &AppState) -> Result<bool, String> {
    let mut turbo = state.turbo.lock().unwrap();
    if turbo.left > 0 {
        turbo.left = 0;
        return Ok(false);
    }
    if !state.bridge.is_running() {
        return Err("Sensör köprüsü çalışmıyor".into());
    }
    if state.bridge.state().controls.is_empty() {
        return Err("Denetlenebilen fan bulunamadı".into());
    }
    let mut tests = state.fan_test.lock().unwrap();
    if tests.busy().is_some() {
        tests.stop();
    }
    turbo.left = SECONDS;
    Ok(true)
}

/// Fans cannot be set or tried out one by one while all of them run at full speed.
pub fn check_off(state: &AppState) -> Result<(), String> {
    match state.turbo.lock().unwrap().left() {
        Some(_) => Err("Turbo soğutma sürüyor; önce onu durdurun".into()),
        None => Ok(()),
    }
}
