//! Per-tick automation on top of the sensor bridge: fan presets / curves, keyboard
//! lighting modes and temperature alerts.

use crate::bridge::Poll;
use crate::state::{AppState, RgbConfig};
use crate::telemetry::{apply_fan_curves, curve_target, FanSmoother};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const PRESETS: &[(&str, &str)] = &[
    ("auto", "Otomatik"),
    ("silent", "Sessiz"),
    ("balanced", "Dengeli"),
    ("performance", "Performans"),
    ("max", "Maksimum"),
    ("custom", "Özel"),
];

pub fn is_preset(name: &str) -> bool {
    PRESETS.iter().any(|p| p.0 == name)
}

/// [temperature °C, fan %] points of a built-in preset.
pub fn preset_points(name: &str) -> Option<&'static [(f32, f32)]> {
    Some(match name {
        "silent" => &[(40.0, 30.0), (60.0, 35.0), (70.0, 45.0), (80.0, 65.0), (88.0, 100.0)],
        "balanced" => &[(40.0, 30.0), (55.0, 40.0), (65.0, 55.0), (75.0, 75.0), (85.0, 100.0)],
        "performance" => &[(40.0, 40.0), (50.0, 50.0), (60.0, 65.0), (70.0, 85.0), (78.0, 100.0)],
        "max" => &[(0.0, 100.0), (100.0, 100.0)],
        _ => return None,
    })
}

const HYSTERESIS_C: f32 = 3.0;

/// Colour for a temperature: blue (cool) → green → yellow → red (hot).
pub fn temperature_color(temp: f32) -> (u8, u8, u8) {
    const STOPS: [(f32, [f32; 3]); 4] = [
        (45.0, [0.0, 90.0, 255.0]),
        (60.0, [0.0, 255.0, 110.0]),
        (75.0, [255.0, 200.0, 0.0]),
        (88.0, [255.0, 0.0, 0.0]),
    ];
    let mut c = STOPS[0].1;
    if temp >= STOPS[3].0 {
        c = STOPS[3].1;
    } else if temp > STOPS[0].0 {
        for w in STOPS.windows(2) {
            if temp <= w[1].0 {
                let k = (temp - w[0].0) / (w[1].0 - w[0].0);
                for i in 0..3 {
                    c[i] = w[0].1[i] + (w[1].1[i] - w[0].1[i]) * k;
                }
                break;
            }
        }
    }
    // Coarse steps so a drifting temperature does not rewrite the EC every second.
    let q = |v: f32| ((v / 17.0).round() * 17.0).clamp(0.0, 255.0) as u8;
    (q(c[0]), q(c[1]), q(c[2]))
}

pub fn rgb_command(cfg: &RgbConfig, temp: Option<f32>) -> String {
    let (r, g, b) = match cfg.mode.as_str() {
        "temperature" => temp.map(temperature_color).unwrap_or((cfg.r, cfg.g, cfg.b)),
        _ => (cfg.r, cfg.g, cfg.b),
    };
    let brightness = if cfg.mode == "off" { 0 } else { cfg.brightness };
    let rainbow = if cfg.mode == "rainbow" { 1 } else { 0 };
    format!("rgb {r} {g} {b} {brightness} {rainbow}")
}

#[derive(Default)]
pub struct Automation {
    /// Preset the fans are currently driven by ("" = nothing applied yet).
    applied: String,
    /// control id -> (temperature acted on, percent sent)
    runtime: HashMap<String, (f32, f32)>,
    /// control id -> temperature average and duty ramp of a preset-driven fan
    smooth: HashMap<String, FanSmoother>,
    bridge_up: bool,
    last_rgb: Option<String>,
    over: HashMap<&'static str, u32>,
    alerted: HashMap<&'static str, Instant>,
    tick: u64,
}

impl Automation {
    pub fn tick(
        &mut self,
        notify: &mut dyn FnMut(String),
        state: &AppState,
        poll: Option<&Poll>,
        cpu_temp: Option<f32>,
        gpu_temp: Option<f32>,
        game_active: bool,
    ) {
        self.tick += 1;
        let settings = state.settings.lock().unwrap().clone();

        match poll {
            Some(p) => {
                if !self.bridge_up {
                    // Fresh connection: everything has to be applied again.
                    self.bridge_up = true;
                    self.applied.clear();
                    self.runtime.clear();
                    self.smooth.clear();
                    self.last_rgb = None;
                }
                let effective = if game_active && settings.game_fan_preset != "none" {
                    settings.game_fan_preset.clone()
                } else {
                    settings.fan_preset.clone()
                };
                self.fans(state, p, &effective, cpu_temp, gpu_temp);
                self.lighting(state, p, settings.rgb.as_ref(), cpu_temp, gpu_temp);
            }
            None => self.bridge_up = false,
        }

        self.alert(notify, "cpu", "İşlemci", cpu_temp, settings.temp_alert_cpu_c);
        self.alert(notify, "gpu", "Ekran kartı", gpu_temp, settings.temp_alert_gpu_c);
    }

    fn fans(&mut self, state: &AppState, poll: &Poll, effective: &str, cpu: Option<f32>, gpu: Option<f32>) {
        if poll.controls.is_empty() {
            self.applied.clear();
            return;
        }
        if self.applied != effective {
            // Leaving or entering a driven preset goes through the firmware's own control;
            // between two driven presets the new duty simply replaces the old one.
            let driven = |p: &str| preset_points(p).is_some();
            if !(driven(&self.applied) && driven(effective)) {
                for c in &poll.controls {
                    let _ = state.bridge.command(&format!("auto {}", c.id));
                }
            }
            self.runtime.clear();
            self.smooth.clear();
            for c in state.fan_curves.lock().unwrap().iter_mut() {
                c.last_temp = None;
                c.last_percent = None;
                c.smoother.reset();
            }
            self.applied = effective.to_string();
        }
        match effective {
            "auto" => {}
            "custom" => apply_fan_curves(state, poll),
            name => {
                let Some(points) = preset_points(name) else { return };
                let hottest = match (cpu, gpu) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
                let mut driven = Vec::new();
                for c in &poll.controls {
                    let label = format!("{} {}", c.name, c.hardware).to_lowercase();
                    // A fan named after one component follows it; anything else follows the hotter one.
                    let temp = if label.contains("gpu") {
                        gpu.or(hottest)
                    } else if label.contains("cpu") {
                        cpu.or(hottest)
                    } else {
                        hottest
                    };
                    let Some(temp) = temp else {
                        // No temperature to steer by: never leave a fan pinned.
                        if self.runtime.remove(&c.id).is_some() {
                            let _ = state.bridge.command(&format!("auto {}", c.id));
                        }
                        self.smooth.remove(&c.id);
                        continue;
                    };
                    driven.push(c.id.clone());
                    let smoother = self.smooth.entry(c.id.clone()).or_default();
                    let temp = smoother.temp(temp);
                    let last = self.runtime.get(&c.id).copied();
                    if let Some((last_temp, _)) = last {
                        if temp < last_temp && last_temp - temp < HYSTERESIS_C {
                            continue;
                        }
                    }
                    let Some(target) = curve_target(points, temp) else { continue };
                    let target = smoother.step(target.clamp(0.0, 100.0));
                    if last.map(|(_, p)| (p - target).abs() >= 1.0).unwrap_or(true) {
                        if state.bridge.command(&format!("set {} {}", c.id, target)).is_ok() {
                            self.runtime.insert(c.id.clone(), (temp, target));
                        }
                    } else if let Some(entry) = self.runtime.get_mut(&c.id) {
                        entry.0 = temp;
                    }
                }
                state.bridge.mark_curve_modes(&driven);
            }
        }
    }

    fn lighting(&mut self, state: &AppState, poll: &Poll, cfg: Option<&RgbConfig>, cpu: Option<f32>, gpu: Option<f32>) {
        let Some(cfg) = cfg else { return };
        if !poll.rgb.as_ref().map(|r| r.supported).unwrap_or(false) {
            return;
        }
        // The temperature mode re-evaluates every few seconds; fixed modes only on change.
        if cfg.mode == "temperature" && self.last_rgb.is_some() && self.tick % 3 != 0 {
            return;
        }
        let hottest = match (cpu, gpu) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let cmd = rgb_command(cfg, hottest);
        if self.last_rgb.as_deref() != Some(cmd.as_str()) && state.bridge.command(&cmd).is_ok() {
            self.last_rgb = Some(cmd);
        }
    }

    fn alert(&mut self, notify: &mut dyn FnMut(String), key: &'static str, label: &str, temp: Option<f32>, limit: f32) {
        let hot = limit > 0.0 && temp.map(|t| t >= limit).unwrap_or(false);
        let count = self.over.entry(key).or_insert(0);
        if !hot {
            *count = 0;
            return;
        }
        *count += 1;
        // Five consecutive seconds over the limit, at most one toast every five minutes.
        if *count < 5 {
            return;
        }
        let recently = self.alerted.get(key).map(|t| t.elapsed() < Duration::from_secs(300)).unwrap_or(false);
        if recently {
            return;
        }
        self.alerted.insert(key, Instant::now());
        notify(format!("{label} {:.0}°C (sınır {limit:.0}°C)", temp.unwrap_or(0.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::{FAN_STEP_DOWN, FAN_STEP_UP};

    #[test]
    fn presets_are_monotonic_and_reach_full_speed() {
        for name in ["silent", "balanced", "performance", "max"] {
            let pts = preset_points(name).unwrap();
            assert!(pts.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1), "{name}");
            assert_eq!(curve_target(pts, 95.0), Some(100.0), "{name} must be flat out when hot");
            assert!(curve_target(pts, 20.0).unwrap() >= 30.0, "{name} never stops a fan");
        }
        assert!(curve_target(preset_points("silent").unwrap(), 65.0) < curve_target(preset_points("performance").unwrap(), 65.0));
        assert!(preset_points("auto").is_none() && preset_points("custom").is_none());
    }

    #[test]
    fn temperature_colour_runs_blue_to_red() {
        assert_eq!(temperature_color(30.0), (0, 85, 255));
        assert_eq!(temperature_color(95.0), (255, 0, 0));
        let (r, g, _) = temperature_color(75.0);
        assert!(r == 255 && g > 150);
        let cfg = RgbConfig { mode: "temperature".into(), r: 1, g: 2, b: 3, brightness: 4 };
        assert_eq!(rgb_command(&cfg, Some(95.0)), "rgb 255 0 0 4 0");
        assert_eq!(rgb_command(&cfg, None), "rgb 1 2 3 4 0");
        let off = RgbConfig { mode: "off".into(), ..cfg.clone() };
        assert_eq!(rgb_command(&off, None), "rgb 1 2 3 0 0");
        let rainbow = RgbConfig { mode: "rainbow".into(), ..cfg };
        assert_eq!(rgb_command(&rainbow, None), "rgb 1 2 3 4 1");
    }

    #[test]
    fn fan_smoother_damps_spikes() {
        let pts = preset_points("balanced").unwrap();
        let mut s = FanSmoother::default();
        // Laptop CPU under bursty load: the raw target swings 73..100 % every second.
        let raw = [74.0, 91.0, 70.0, 89.0, 70.0, 91.0, 69.0, 90.0, 70.0, 91.0, 70.0, 89.0];
        let mut out = Vec::new();
        for t in raw {
            let mean = s.temp(t);
            out.push(s.step(curve_target(pts, mean).unwrap()));
        }
        assert_eq!(out[0], 73.0); // first reading goes straight to the curve
        for w in out.windows(2) {
            let d = w[1] - w[0];
            assert!(d <= FAN_STEP_UP && -d <= FAN_STEP_DOWN, "jump {d} in {out:?}");
        }
        // Once the window fills, the duty settles instead of following each spike.
        let tail = &out[8..];
        let spread = tail.iter().cloned().fold(f32::MIN, f32::max) - tail.iter().cloned().fold(f32::MAX, f32::min);
        assert!(spread <= 6.0, "{out:?}");

        // A real, sustained rise still reaches full speed.
        for _ in 0..20 {
            let mean = s.temp(95.0);
            s.step(curve_target(pts, mean).unwrap());
        }
        assert_eq!(s.step(100.0), 100.0);
    }
}
