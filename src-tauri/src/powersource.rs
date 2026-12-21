//! Laptop power-source switch: a power plan and a refresh rate for "plugged in" and for
//! "on battery". Acts only when the source or these settings change (and once at start-up),
//! so a change the user makes by hand in between is left alone.

use crate::state::{AppState, PowerSourceConfig};
use crate::util::from_wide;
use crate::winproc;
use windows_sys::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplayDevicesW, EnumDisplaySettingsW, CDS_UPDATEREGISTRY, DEVMODEW,
    DISPLAY_DEVICEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, ENUM_CURRENT_SETTINGS,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

/// true = plugged in, false = on battery, None = unknown (or no battery to speak of).
pub fn on_ac() -> Option<bool> {
    unsafe {
        let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut s) == 0 {
            return None;
        }
        match s.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

/// What one power source asks for; "none" / 0 mean "leave alone".
#[derive(Debug, PartialEq)]
pub struct Target<'a> {
    pub plan: Option<&'a str>,
    pub refresh_hz: Option<u32>,
}

pub fn target(cfg: &PowerSourceConfig, ac: bool) -> Target<'_> {
    let (plan, hz) = if ac { (&cfg.ac_plan, cfg.ac_refresh_hz) } else { (&cfg.battery_plan, cfg.battery_refresh_hz) };
    Target {
        plan: (!plan.is_empty() && plan != "none").then_some(plan.as_str()),
        refresh_hz: (hz > 0).then_some(hz),
    }
}

/// The primary display's device name (NUL-terminated) and its current mode.
fn primary_display() -> Option<([u16; 32], DEVMODEW)> {
    unsafe {
        let mut i = 0u32;
        loop {
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) == 0 {
                return None;
            }
            i += 1;
            // DISPLAY_DEVICE_ATTACHED_TO_DESKTOP | DISPLAY_DEVICE_PRIMARY_DEVICE
            if dd.StateFlags & 0x5 != 0x5 {
                continue;
            }
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(dd.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) == 0 {
                return None;
            }
            return Some((dd.DeviceName, dm));
        }
    }
}

/// Sets the primary display's refresh rate (resolution unchanged) and keeps it across restarts,
/// like the Settings app does. Ok(false) when it already runs at `hz`.
pub fn set_primary_refresh(hz: u32) -> Result<bool, String> {
    let (name, mut dm) = primary_display().ok_or("Ana ekran bulunamadı")?;
    if dm.dmDisplayFrequency == hz {
        return Ok(false);
    }
    let rates = crate::hardware::refresh_rates(&name, &dm);
    if !rates.contains(&hz) {
        return Err(format!("{} {hz} Hz desteklemiyor ({:?})", from_wide(&name), rates));
    }
    dm.dmDisplayFrequency = hz;
    dm.dmFields = DM_DISPLAYFREQUENCY;
    let rc = unsafe {
        ChangeDisplaySettingsExW(name.as_ptr(), &dm, std::ptr::null_mut(), CDS_UPDATEREGISTRY, std::ptr::null())
    };
    if rc != DISP_CHANGE_SUCCESSFUL {
        return Err(format!("Yenileme hızı değiştirilemedi (kod {rc})"));
    }
    Ok(true)
}

/// Remembers what was last applied, so the switch runs only on a change.
#[derive(Default)]
pub struct PowerSourceWatch {
    last: Option<(bool, PowerSourceConfig)>,
}

impl PowerSourceWatch {
    /// Called every telemetry tick. Returns (level, message) log lines of what it changed, if anything.
    pub fn tick(&mut self, state: &AppState) -> Vec<(&'static str, String)> {
        let (cfg, game_plan_set) = {
            let s = state.settings.lock().unwrap();
            (s.power_source.clone(), s.power_plan_on_game != "none")
        };
        if !cfg.enabled {
            self.last = None;
            return vec![];
        }
        let Some(ac) = on_ac() else { return vec![] };
        if self.last.as_ref().is_some_and(|(a, c)| *a == ac && *c == cfg) {
            return vec![];
        }
        self.last = Some((ac, cfg.clone()));

        let source = if ac { "Prize takılı" } else { "Pilde" };
        let t = target(&cfg, ac);
        let mut log = Vec::new();

        if let Some(plan) = t.plan {
            let name = winproc::list_power_plans()
                .into_iter()
                .find(|p| p.guid == plan)
                .map(|p| p.name)
                .unwrap_or_else(|| plan.to_string());
            let deferred =
                state.optimizer.lock().unwrap().defer_power_plan(plan, game_plan_set, &state.data_dir);
            if deferred {
                log.push(("info", format!("{source}: oyun bitince güç planı → {name}")));
            } else if winproc::active_power_plan().as_deref() != Some(plan) {
                match winproc::set_power_plan(plan) {
                    Ok(()) => log.push(("info", format!("{source}: güç planı → {name}"))),
                    Err(e) => log.push(("error", format!("{source}: {e}"))),
                }
            }
        }
        if let Some(hz) = t.refresh_hz {
            match set_primary_refresh(hz) {
                Ok(true) => log.push(("info", format!("{source}: ekran yenileme hızı → {hz} Hz"))),
                Ok(false) => {}
                Err(e) => log.push(("error", format!("{source}: {e}"))),
            }
        }
        log
    }
}
