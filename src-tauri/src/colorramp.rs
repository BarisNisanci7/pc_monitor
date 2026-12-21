//! Screen colour modes through the display gamma ramp (warmer light for reading / evening).
//! Works on every GPU without admin rights; the ramp is reset by Windows on a mode change
//! or wake from sleep, so the telemetry loop re-applies it when it drifts. Windows refuses
//! ramps too far from neutral, so a strong mode falls back to the strongest it accepts.

use windows_sys::Win32::Graphics::Gdi::{
    CreateDCW, DeleteDC, EnumDisplayDevicesW, DISPLAY_DEVICEW, HDC,
};
use windows_sys::Win32::UI::ColorSystem::{GetDeviceGammaRamp, SetDeviceGammaRamp};

pub type Ramp = [[u16; 256]; 3];

/// Channel multipliers (red, green, blue) for a mode; None for an unknown name.
pub fn mode_scale(mode: &str) -> Option<[f32; 3]> {
    Some(match mode {
        "standard" => [1.0, 1.0, 1.0],
        // ~5000 K: a little less blue for long reading.
        "reading" => [1.0, 0.94, 0.82],
        // ~4000 K
        "warm" => [1.0, 0.86, 0.68],
        // ~3000 K, evening
        "night" => [1.0, 0.74, 0.48],
        _ => return None,
    })
}

/// A ramp blending neutral (t = 0) toward `scale` (t = 1) (pure; unit-tested).
pub fn build(scale: [f32; 3], t: f32) -> Ramp {
    let mut r = [[0u16; 256]; 3];
    for (c, ch) in r.iter_mut().enumerate() {
        let k = 1.0 + (scale[c] - 1.0) * t.clamp(0.0, 1.0);
        for (i, v) in ch.iter_mut().enumerate() {
            *v = ((i as f32 * 257.0) * k).round().clamp(0.0, 65535.0) as u16;
        }
    }
    r
}

/// True when two ramps are the same up to rounding (Windows may echo values back ±1).
pub fn close(a: &Ramp, b: &Ramp) -> bool {
    a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| x.abs_diff(*y) <= 256)
}

/// Device names of the displays attached to the desktop.
fn displays() -> Vec<[u16; 32]> {
    let mut out = Vec::new();
    unsafe {
        for i in 0.. {
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) == 0 {
                break;
            }
            // DISPLAY_DEVICE_ATTACHED_TO_DESKTOP
            if dd.StateFlags & 0x1 != 0 {
                out.push(dd.DeviceName);
            }
        }
    }
    out
}

fn with_dc<T>(name: &[u16; 32], f: impl FnOnce(HDC) -> T) -> Option<T> {
    unsafe {
        let dc = CreateDCW(std::ptr::null(), name.as_ptr(), std::ptr::null(), std::ptr::null());
        if dc.is_null() {
            return None;
        }
        let r = f(dc);
        DeleteDC(dc);
        Some(r)
    }
}

/// The first display's current ramp.
pub fn current() -> Option<Ramp> {
    let d = displays().into_iter().next()?;
    with_dc(&d, |dc| unsafe {
        let mut r: Ramp = [[0; 256]; 3];
        (GetDeviceGammaRamp(dc, r.as_mut_ptr() as *mut _) != 0).then_some(r)
    })
    .flatten()
}

fn set_all(r: &Ramp) -> bool {
    let ds = displays();
    !ds.is_empty() && ds.iter().all(|d| with_dc(d, |dc| unsafe { SetDeviceGammaRamp(dc, r.as_ptr() as *const _) != 0 }).unwrap_or(false))
}

/// What applying a mode did.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// 1.0 = the mode in full; less when Windows only took a milder ramp.
    pub strength: f32,
    pub ramp: Ramp,
}

/// Applies a mode to every display, as strong as Windows allows.
pub fn apply(mode: &str) -> Result<Applied, String> {
    let scale = mode_scale(mode).ok_or_else(|| format!("Bilinmeyen renk modu: {mode}"))?;
    for step in (1..=10).rev() {
        let t = step as f32 / 10.0;
        let ramp = build(scale, t);
        if set_all(&ramp) {
            return Ok(Applied { strength: t, ramp });
        }
        if mode == "standard" {
            break;
        }
    }
    Err("Windows ekran renk ayarını kabul etmedi".into())
}

/// Keeps the chosen mode on screen: re-applies after Windows resets the ramp (mode change, sleep).
#[derive(Default)]
pub struct Keeper {
    mode: String,
    applied: Option<Ramp>,
    pub strength: f32,
    pub error: Option<String>,
}

pub static KEEPER: std::sync::Mutex<Keeper> =
    std::sync::Mutex::new(Keeper { mode: String::new(), applied: None, strength: 0.0, error: None });

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ColorModeStatus {
    pub mode: String,
    /// 0–1; below 1 when Windows only accepted a milder ramp.
    pub strength: f32,
    pub error: Option<String>,
}

impl Keeper {
    pub fn status(&self) -> ColorModeStatus {
        ColorModeStatus { mode: self.mode.clone(), strength: self.strength, error: self.error.clone() }
    }

    /// Called every few seconds with the setting. Returns a message when something was applied.
    pub fn tick(&mut self, mode: &str) -> Option<String> {
        if mode != self.mode {
            let first = self.mode.is_empty();
            self.mode = mode.to_string();
            // Nothing to undo at start-up when the setting is the neutral one.
            if first && mode == "standard" {
                return None;
            }
            return Some(self.set(mode));
        }
        if mode == "standard" {
            return None;
        }
        let drifted = match (&self.applied, current()) {
            (Some(want), Some(now)) => !close(want, &now),
            _ => false,
        };
        drifted.then(|| self.set(mode))
    }

    fn set(&mut self, mode: &str) -> String {
        match apply(mode) {
            Ok(a) => {
                self.strength = a.strength;
                self.applied = Some(a.ramp);
                self.error = None;
                if a.strength < 1.0 {
                    format!("Ekran renk modu uygulandı (Windows sınırı nedeniyle %{:.0} güçte)", a.strength * 100.0)
                } else {
                    "Ekran renk modu uygulandı".into()
                }
            }
            Err(e) => {
                self.applied = None;
                self.error = Some(e.clone());
                e
            }
        }
    }
}

/// Puts the screen back to neutral (on exit) if a mode was put on it.
pub fn reset() {
    let mut k = KEEPER.lock().unwrap();
    if k.applied.is_some() || k.mode.is_empty() {
        let _ = apply("standard");
    }
    k.applied = None;
}
