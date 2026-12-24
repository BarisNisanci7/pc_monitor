//! Per-tick automation on top of the sensor bridge: fan presets / curves, keyboard
//! lighting modes and temperature alerts.

use crate::bridge::Poll;
use crate::guard::Part;
use crate::state::{AppState, RgbConfig, TempStop};
use crate::telemetry::{apply_fan_curves, curve_target, held, hotter, within, FanSmoother};
use std::collections::{HashMap, HashSet, VecDeque};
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

/// How long the night limit stays out of the way after critical heat. Back at once, it would
/// only make the fans go up and down all night.
const LIMIT_REST_TICKS: u64 = 30 * 60;
const HYSTERESIS_C: f32 = 3.0;

/// Built-in temperature ramp: blue (cool) → green → yellow → red (hot). Mirrored by DEFAULT_TEMP_STOPS in src/lib/types.ts.
pub fn default_temp_stops() -> Vec<TempStop> {
    let s = |temp_c: f32, r: u8, g: u8, b: u8| TempStop { temp_c, r, g, b };
    vec![s(45.0, 0, 90, 255), s(60.0, 0, 255, 110), s(75.0, 255, 200, 0), s(88.0, 255, 0, 0)]
}

pub const TEMP_STOPS_MIN: usize = 2;
pub const TEMP_STOPS_MAX: usize = 6;

/// The single check for user stops (the UI applies the same limits): 2-6 stops, 0-120 °C,
/// strictly rising temperatures. Every caller that stores or uses stops goes through here.
pub fn validate_temp_stops(stops: &[TempStop]) -> Result<(), String> {
    if stops.len() < TEMP_STOPS_MIN || stops.len() > TEMP_STOPS_MAX {
        return Err(format!("Sıcaklık modunda {TEMP_STOPS_MIN} ile {TEMP_STOPS_MAX} arası renk durağı olmalı"));
    }
    if stops.iter().any(|s| !s.temp_c.is_finite() || s.temp_c < 0.0 || s.temp_c > 120.0) {
        return Err("Durak sıcaklıkları 0 ile 120 °C arasında olmalı".into());
    }
    if stops.windows(2).any(|w| w[1].temp_c <= w[0].temp_c) {
        return Err("Durak sıcaklıkları küçükten büyüğe ve birbirinden farklı olmalı".into());
    }
    Ok(())
}

/// Colour for a temperature along the stops, blended linearly between neighbours
/// (the same as the CSS gradient the UI previews it with).
pub fn temperature_color(temp: f32, stops: &[TempStop]) -> (u8, u8, u8) {
    let rgb = |s: &TempStop| [s.r as f32, s.g as f32, s.b as f32];
    let (first, last) = (&stops[0], &stops[stops.len() - 1]);
    let mut c = rgb(first);
    if temp >= last.temp_c {
        c = rgb(last);
    } else if temp > first.temp_c {
        for w in stops.windows(2) {
            if temp <= w[1].temp_c {
                let k = (temp - w[0].temp_c) / (w[1].temp_c - w[0].temp_c);
                let (a, b) = (rgb(&w[0]), rgb(&w[1]));
                for i in 0..3 {
                    c[i] = a[i] + (b[i] - a[i]) * k;
                }
                break;
            }
        }
    }
    // Rounded once here; the fader glides between whatever values arrive.
    let u = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    (u(c[0]), u(c[1]), u(c[2]))
}

/// The colour the temperature mode wants at `temp` (the user's stops, or the built-in ramp
/// when they are missing or invalid); the fixed colour when there is no temperature.
pub fn temperature_target(cfg: &RgbConfig, temp: Option<f32>) -> (u8, u8, u8) {
    let custom = cfg.temp_stops.as_ref().filter(|s| validate_temp_stops(s).is_ok());
    let stops = custom.cloned().unwrap_or_else(default_temp_stops);
    temp.map(|t| temperature_color(t, &stops)).unwrap_or((cfg.r, cfg.g, cfg.b))
}

/// The colour a fixed-mode command leaves on the lights (None for rainbow), so a later fade starts there.
pub fn rgb_shown(cfg: &RgbConfig) -> Option<[u8; 3]> {
    (cfg.mode != "rainbow").then_some([cfg.r, cfg.g, cfg.b])
}

pub fn rgb_command(cfg: &RgbConfig, temp: Option<f32>) -> String {
    let (r, g, b) = match cfg.mode.as_str() {
        "temperature" => temperature_target(cfg, temp),
        _ => (cfg.r, cfg.g, cfg.b),
    };
    let brightness = if cfg.mode == "off" { 0 } else { cfg.brightness };
    match cfg.mode.as_str() {
        // Not a bridge command: tells the loop the breathing target changed.
        "breathing" => format!("breathe {r} {g} {b} {brightness}"),
        // The controller runs this one, so it has to know the speed.
        "rainbow" => format!("rgb {r} {g} {b} {brightness} 1 {}", cfg.speed),
        _ => format!("rgb {r} {g} {b} {brightness} 0"),
    }
}

/// Fans during a game: the game's own preset, else the general in-game one, else the usual one.
pub fn effective_fan_preset(settings: &crate::state::Settings, in_game: bool, look: Option<&crate::state::GameLook>) -> String {
    if in_game {
        if let Some(l) = look.filter(|l| l.fan_preset != "none" && is_preset(&l.fan_preset)) {
            return l.fan_preset.clone();
        }
        if settings.game_fan_preset != "none" {
            return settings.game_fan_preset.clone();
        }
    }
    settings.fan_preset.clone()
}

/// Ticks (seconds) between two "rgbhold" commands.
pub const LIGHT_HOLD_TICKS: u64 = 5;
/// Controllers other programs and Windows can take over behind our back.
const LIGHT_HOLD_KIND: &str = "rgb-fusion2";

/// What the fans go back to after full speed.
struct BeforeBoost {
    preset: String,
    /// (control id, percent) of the fans the user had set by hand.
    by_hand: Vec<(String, f32)>,
}

/// A fan being tried out, and how it ran before.
struct Lent {
    id: String,
    preset: String,
    by_hand: Option<f32>,
}

/// Fans the user gave a fixed speed. Under a preset or a curve "manual" only means that we set
/// the speed ourselves.
fn set_by_hand(state: &AppState, poll: &Poll, effective: &str) -> Vec<(String, f32)> {
    let curves = state.fan_curves.lock().unwrap();
    let on_curve = |id: &str| effective == "custom" && curves.iter().any(|c| c.enabled && c.control_id == id);
    poll.controls
        .iter()
        .filter(|c| preset_points(effective).is_none() && c.mode == "manual" && !on_curve(&c.id))
        .filter_map(|c| Some((c.id.clone(), c.percent?.round())))
        .collect()
}

#[derive(Default)]
pub struct Automation {
    /// Preset the fans are currently driven by ("" = nothing applied yet).
    applied: String,
    /// control id -> (temperature acted on, percent sent)
    runtime: HashMap<String, (f32, f32)>,
    /// control id -> temperature average and duty ramp of a preset-driven fan
    smooth: HashMap<String, FanSmoother>,
    /// The night limit proved too low for the heat; it is left out up to this tick.
    limit_rests_until: u64,
    /// Set while every fan is at full speed because of critical heat or turbo.
    boosted: Option<BeforeBoost>,
    /// A fan being tried out.
    lent: Option<Lent>,
    bridge_up: bool,
    last_rgb: Option<String>,
    /// Smoothed temperature the temperature lighting mode follows.
    light_temp: Option<f32>,
    over: HashMap<&'static str, u32>,
    alerted: HashMap<&'static str, Instant>,
    throttle: ThrottleWatch,
    sched: crate::lightsched::Watch,
    tick: u64,
}

pub const ALERT_TITLE_TEMP: &str = "PC Monitor — yüksek sıcaklık";
pub const ALERT_TITLE_THROTTLE: &str = "PC Monitor — işlemci kısılıyor";

/// Seconds of a game session looked at, and how many of them must be throttled.
pub const THROTTLE_WINDOW: usize = 60;
pub const THROTTLE_MIN: usize = 40;

/// Watches a game session for sustained throttling and speaks up once per reason per session.
#[derive(Default)]
pub struct ThrottleWatch {
    window: VecDeque<Option<&'static str>>,
    alerted: HashSet<&'static str>,
}

impl ThrottleWatch {
    /// One sample a second. `None` from `in_game` ends the session (and forgets it).
    pub fn feed(&mut self, in_game: bool, reason: Option<&'static str>, limit_w: Option<f32>) -> Option<String> {
        if !in_game {
            self.window.clear();
            self.alerted.clear();
            return None;
        }
        self.window.push_back(reason);
        while self.window.len() > THROTTLE_WINDOW {
            self.window.pop_front();
        }
        if self.window.len() < THROTTLE_WINDOW {
            return None;
        }
        for r in ["thermal", "power", "current"] {
            let n = self.window.iter().filter(|x| **x == Some(r)).count();
            if n < THROTTLE_MIN || self.alerted.contains(r) {
                continue;
            }
            self.alerted.insert(r);
            let share = n * 100 / THROTTLE_WINDOW;
            if crate::i18n::en() {
                return Some(match r {
                    "thermal" => format!(
                        "During the game the CPU was at its temperature limit for {share}% of the last minute and is slowing down. Check the fans and airflow."
                    ),
                    "power" => {
                        let w = limit_w.map(|w| format!(" ({w:.0} W)")).unwrap_or_default();
                        format!("During the game the CPU was at its power limit{w} for {share}% of the last minute. On a laptop, check the maker's power mode.")
                    }
                    _ => format!("During the game the CPU was at its current limit (TDC / EDC) for {share}% of the last minute."),
                });
            }
            return Some(match r {
                "thermal" => format!(
                    "Oyun sırasında işlemci son 1 dakikanın %{share}'inde sıcaklık sınırındaydı; hızı düşüyor. Fanları ve hava akışını kontrol edin."
                ),
                "power" => {
                    let w = limit_w.map(|w| format!(" ({w:.0} W)")).unwrap_or_default();
                    format!(
                        "Oyun sırasında işlemci son 1 dakikanın %{share}'inde güç limitindeydi{w}. Dizüstündeyseniz üreticinin güç modunu kontrol edin."
                    )
                }
                _ => format!("Oyun sırasında işlemci son 1 dakikanın %{share}'inde akım limitindeydi (TDC / EDC)."),
            });
        }
        None
    }
}

impl Automation {
    /// Another program had the lights: the next tick sends ours from scratch.
    pub fn resend_lights(&mut self, state: &AppState) {
        self.last_rgb = None;
        state.lighting.reset();
    }

    pub fn tick(
        &mut self,
        notify: &mut dyn FnMut(&str, String),
        state: &AppState,
        poll: Option<&Poll>,
        cpu_temp: Option<f32>,
        gpu_temp: Option<f32>,
        game: Option<&str>,
    ) {
        self.tick += 1;
        let settings = state.settings.lock().unwrap().clone();
        let game_active = game.is_some();
        let look = game.and_then(|id| settings.game_looks.get(id));
        let boost = state.guard.lock().unwrap().boost();
        let turbo = state.turbo.lock().unwrap().tick();

        match poll {
            Some(p) => {
                if !self.bridge_up {
                    // Fresh connection: everything has to be applied again.
                    self.bridge_up = true;
                    self.applied.clear();
                    self.runtime.clear();
                    self.smooth.clear();
                    self.boosted = None;
                    self.lent = None;
                    self.last_rgb = None;
                    state.lighting.reset();
                }
                let effective = effective_fan_preset(&settings, game_active, look);
                if boost.is_some() {
                    self.limit_rests_until = self.tick + LIMIT_REST_TICKS;
                }
                let limit = (effective != "auto" && self.tick > self.limit_rests_until)
                    .then(|| crate::nightfan::limit_at(&settings.fan_night, &settings.guard, crate::lightsched::minute_of_day()))
                    .flatten();
                state.bridge.set_fan_limit(limit);
                let returned = self.lend(state, p, &effective);
                if boost.is_some() || turbo {
                    self.full_speed(state, p, &effective, returned);
                } else {
                    let before = self.boosted.take();
                    if before.is_some() {
                        self.applied.clear();
                    }
                    self.fans(state, p, &effective, cpu_temp, gpu_temp, limit);
                    for (id, percent) in before.filter(|b| b.preset == effective).map(|b| b.by_hand).unwrap_or_default() {
                        let _ = state.bridge.command(&format!("set {id} {percent}"));
                    }
                }
                // A game's own lighting replaces the usual one while it runs.
                let base = look.and_then(|l| l.rgb.as_ref()).or(settings.rgb.as_ref());
                let rgb = base.map(|c| match settings.lights_off {
                    true => RgbConfig { mode: "off".into(), ..c.clone() },
                    false => self.scheduled(c, &settings.light_schedule, game_active),
                });
                self.lighting(state, p, rgb.as_ref(), cpu_temp, gpu_temp);
            }
            None => {
                self.bridge_up = false;
                state.bridge.set_fan_limit(None);
            }
        }

        // The guard has already spoken up about the part it runs the fans for.
        if boost != Some(Part::Cpu) {
            self.alert(notify, "cpu", "İşlemci", cpu_temp, settings.temp_alert_cpu_c);
        }
        if boost != Some(Part::Gpu) {
            self.alert(notify, "gpu", "Ekran kartı", gpu_temp, settings.temp_alert_gpu_c);
        }

        let limits = poll.and_then(|p| p.cpu_limits.as_ref()).map(crate::telemetry::limit_sample);
        let watching = game_active && settings.throttle_alert;
        let reason = limits.as_ref().and_then(|l| l.reason);
        if let Some(body) = self.throttle.feed(watching, reason, limits.and_then(|l| l.power_limit_w)) {
            notify(ALERT_TITLE_THROTTLE, body);
        }
    }

    fn is_lent(&self, id: &str) -> bool {
        self.lent.as_ref().is_some_and(|l| l.id == id)
    }

    /// Keeps away from a fan while it is being tried out. Afterwards the board has it again, it
    /// gets back a speed that was set by hand, and a preset or curve starts over with it.
    fn lend(&mut self, state: &AppState, poll: &Poll, effective: &str) -> Option<Lent> {
        let busy = state.fan_test.lock().unwrap().busy().map(str::to_string);
        let returned = self.lent.take_if(|l| Some(&l.id) != busy.as_ref());
        if let Some(l) = &returned {
            // A laptop's controller hands back both of its fans at once.
            let shared = poll.controls.iter().any(|c| c.id == l.id && matches!(c.backend.as_str(), "uniwill" | "clevo"));
            let again = |id: &str| shared || id == l.id;
            let mut by_hand = if shared { set_by_hand(state, poll, effective) } else { Vec::new() };
            by_hand.retain(|(id, _)| *id != l.id);
            by_hand.extend(l.by_hand.filter(|_| l.preset == effective).map(|percent| (l.id.clone(), percent)));
            let _ = state.bridge.command(&format!("auto {}", l.id));
            for (id, percent) in by_hand {
                let _ = state.bridge.command(&format!("set {id} {percent}"));
            }
            self.runtime.retain(|id, _| !again(id));
            self.smooth.retain(|id, _| !again(id));
            for c in state.fan_curves.lock().unwrap().iter_mut().filter(|c| again(&c.control_id)) {
                c.last_temp = None;
                c.last_percent = None;
                c.smoother.reset();
            }
        }
        if let (Some(id), None) = (busy, &self.lent) {
            let by_hand = set_by_hand(state, poll, effective).into_iter().find(|(c, _)| *c == id).map(|(_, percent)| percent);
            self.lent = Some(Lent { id, preset: effective.to_string(), by_hand });
        }
        returned
    }

    /// Critical heat or turbo: every fan flat out, whatever preset, curve or hand-set speed is in use.
    /// `returned`: a fan whose test ended in this very second.
    fn full_speed(&mut self, state: &AppState, poll: &Poll, effective: &str, returned: Option<Lent>) {
        let first = self.boosted.is_none();
        if first {
            let by_hand = set_by_hand(state, poll, effective);
            self.boosted = Some(BeforeBoost { preset: effective.to_string(), by_hand });
        }
        // `poll` shows a fan being tried out at its test's setting; what counts is the one from before.
        if let (Some(b), Some(l)) = (self.boosted.as_mut(), returned.as_ref().or(self.lent.as_ref())) {
            b.by_hand.retain(|(id, _)| *id != l.id);
            b.by_hand.extend(l.by_hand.map(|percent| (l.id.clone(), percent)));
        }
        state.bridge.mark_curve_modes(&[]);
        for c in &poll.controls {
            if first || c.percent.is_some_and(|p| p < 95.0) {
                let _ = state.bridge.command(&format!("set {} 100", c.id));
            }
        }
    }

    fn fans(&mut self, state: &AppState, poll: &Poll, effective: &str, cpu: Option<f32>, gpu: Option<f32>, limit: Option<f32>) {
        if poll.controls.is_empty() {
            self.applied.clear();
            return;
        }
        if self.applied != effective {
            // Leaving or entering a driven preset goes through the firmware's own control;
            // between two driven presets the new duty simply replaces the old one.
            let driven = |p: &str| preset_points(p).is_some();
            let between = driven(&self.applied) && driven(effective);
            // Pumps go back to the board every time: only the "max" preset drives them.
            for c in poll.controls.iter().filter(|c| (!between || c.is_pump()) && !self.is_lent(&c.id)) {
                let _ = state.bridge.command(&format!("auto {}", c.id));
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
            "auto" => state.bridge.mark_curve_modes(&[]),
            "custom" => apply_fan_curves(state, poll, hotter(cpu, gpu), limit, self.lent.as_ref().map(|l| l.id.as_str())),
            name => {
                let Some(points) = preset_points(name) else { return };
                let hottest = hotter(cpu, gpu);
                let mut driven = Vec::new();
                for c in &poll.controls {
                    // Slowing a pump down saves little noise and costs a lot of cooling.
                    if c.is_pump() && name != "max" {
                        continue;
                    }
                    if self.is_lent(&c.id) {
                        driven.push(c.id.clone());
                        continue;
                    }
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
                    let temp = held(temp, last.map(|(t, _)| t), HYSTERESIS_C);
                    let Some(target) = curve_target(points, temp) else { continue };
                    let target = smoother.step(within(target, limit, c));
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

    /// The user's lighting, or "off" while the schedule says so.
    fn scheduled(&mut self, cfg: &RgbConfig, sched: &crate::lightsched::LightSchedule, in_game: bool) -> RgbConfig {
        let any = sched.off_when_locked || sched.idle_minutes > 0 || sched.hours_enabled;
        if !any || cfg.mode == "off" {
            return cfg.clone();
        }
        let probe = self.sched.probe(in_game);
        match crate::lightsched::off_reason(sched, &probe) {
            Some(_) => RgbConfig { mode: "off".into(), ..cfg.clone() },
            None => cfg.clone(),
        }
    }

    fn lighting(&mut self, state: &AppState, poll: &Poll, cfg: Option<&RgbConfig>, cpu: Option<f32>, gpu: Option<f32>) {
        let Some(cfg) = cfg else { return };
        let Some(device) = poll.rgb.as_ref().filter(|r| r.supported) else { return };
        if self.last_rgb.is_some() && device.kind == LIGHT_HOLD_KIND && self.tick % LIGHT_HOLD_TICKS == 0 {
            if let Err(e) = state.lighting.hold() {
                crate::errlog::error(format!("aydınlatma: {e}"));
            }
        }
        let hottest = hotter(cpu, gpu);
        // Smoothed, so a momentary spike tints the lights a little instead of flashing them:
        // the first reading is taken as is, later ones move it a share of the way.
        let hottest = match (hottest, self.light_temp) {
            (Some(t), Some(prev)) => Some(prev + (t - prev) * crate::fade::pace(cfg.speed).temp_alpha),
            (t, _) => t,
        };
        self.light_temp = hottest;
        let cmd = rgb_command(cfg, hottest);
        // The moving modes are asked for on every tick: that changes nothing while they run,
        // and starts them again after an error stopped them.
        let moving = matches!(cfg.mode.as_str(), "temperature" | "breathing");
        if !moving && self.last_rgb.as_deref() == Some(cmd.as_str()) {
            return;
        }
        if cfg.mode == "temperature" {
            // Every tick: the fader glides to a new colour instead of jumping to it.
            let (r, g, b) = temperature_target(cfg, hottest);
            state.lighting.fade_to([r, g, b], cfg.brightness, cfg.speed);
            self.last_rgb = Some(cmd);
        } else if cfg.mode == "breathing" {
            // The fader keeps breathing on its own until something else is sent.
            state.lighting.breathe([cfg.r, cfg.g, cfg.b], cfg.brightness, cfg.speed);
            self.last_rgb = Some(cmd);
        } else if state.lighting.send_now(&cmd, rgb_shown(cfg)).is_ok() {
            self.last_rgb = Some(cmd);
        }
    }

    fn alert(&mut self, notify: &mut dyn FnMut(&str, String), key: &'static str, label: &str, temp: Option<f32>, limit: f32) {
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
        let t = temp.unwrap_or(0.0);
        let body = if crate::i18n::en() {
            format!("{} {t:.0}°C (limit {limit:.0}°C)", crate::i18n::tr(label))
        } else {
            format!("{label} {t:.0}°C (sınır {limit:.0}°C)")
        };
        notify(ALERT_TITLE_TEMP, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::{FAN_STEP_DOWN, FAN_STEP_UP};

    #[test]
    fn throttle_alert_once_per_session() {
        let mut w = ThrottleWatch::default();
        // A minute at the power limit with a few free seconds: one alert.
        let mut said = Vec::new();
        for i in 0..THROTTLE_WINDOW {
            let r = if i % 4 == 0 { None } else { Some("power") };
            said.extend(w.feed(true, r, Some(45.0)));
        }
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("güç limitinde") && said[0].contains("45 W"), "{}", said[0]);
        // Still throttled: no repeat in the same session.
        for _ in 0..200 {
            assert!(w.feed(true, Some("power"), Some(45.0)).is_none());
        }
        // A new session may alert again.
        assert!(w.feed(false, None, None).is_none());
        let n = (0..THROTTLE_WINDOW).filter_map(|_| w.feed(true, Some("power"), None)).count();
        assert_eq!(n, 1);
        // Brief or scattered throttling stays quiet.
        let mut w = ThrottleWatch::default();
        for i in 0..300 {
            let r = if i % 2 == 0 { Some("thermal") } else { None };
            assert!(w.feed(true, r, None).is_none());
        }
        // Nothing outside a game.
        let mut w = ThrottleWatch::default();
        for _ in 0..300 {
            assert!(w.feed(false, Some("thermal"), None).is_none());
        }
    }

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
        let d = default_temp_stops();
        assert!(validate_temp_stops(&d).is_ok());
        assert_eq!(temperature_color(30.0, &d), (0, 90, 255));
        assert_eq!(temperature_color(95.0, &d), (255, 0, 0));
        let (r, g, _) = temperature_color(75.0, &d);
        assert!(r == 255 && g > 150);
        let cfg = RgbConfig { mode: "temperature".into(), r: 1, g: 2, b: 3, brightness: 4, temp_stops: None, speed: 2 };
        assert_eq!(rgb_command(&cfg, Some(95.0)), "rgb 255 0 0 4 0");
        assert_eq!(rgb_command(&cfg, None), "rgb 1 2 3 4 0");
        let off = RgbConfig { mode: "off".into(), ..cfg.clone() };
        assert_eq!(rgb_command(&off, None), "rgb 1 2 3 0 0");
        let rainbow = RgbConfig { mode: "rainbow".into(), ..cfg };
        assert_eq!(rgb_command(&rainbow, None), "rgb 1 2 3 4 1 2");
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

    #[test]
    fn custom_stops_pick_the_users_colours() {
        let s = |temp_c: f32, r: u8, g: u8, b: u8| TempStop { temp_c, r, g, b };
        // Green when cool, blue in between, red when hot.
        let stops = vec![s(40.0, 0, 255, 0), s(60.0, 0, 0, 255), s(80.0, 255, 0, 0)];
        let cfg = RgbConfig { mode: "temperature".into(), r: 9, g: 9, b: 9, brightness: 5, temp_stops: Some(stops.clone()), speed: 3 };
        assert_eq!(rgb_command(&cfg, Some(30.0)), "rgb 0 255 0 5 0");
        assert_eq!(rgb_command(&cfg, Some(60.0)), "rgb 0 0 255 5 0");
        assert_eq!(rgb_command(&cfg, Some(90.0)), "rgb 255 0 0 5 0");
        let (r, g, b) = temperature_color(50.0, &stops);
        assert!(r == 0 && g > 100 && b > 100, "halfway green -> blue blends both");
        // An invalid list never reaches the controller: the built-in ramp is used instead.
        let bad = RgbConfig { temp_stops: Some(vec![s(60.0, 0, 255, 0), s(50.0, 255, 0, 0)]), ..cfg };
        assert_eq!(rgb_command(&bad, Some(95.0)), "rgb 255 0 0 5 0");
        assert_eq!(rgb_command(&bad, Some(30.0)), "rgb 0 90 255 5 0");
    }

    #[test]
    fn stop_validation_limits() {
        let s = |temp_c: f32| TempStop { temp_c, r: 0, g: 0, b: 0 };
        assert!(validate_temp_stops(&[s(50.0)]).is_err(), "one stop is not a ramp");
        assert!(validate_temp_stops(&[s(50.0), s(50.0)]).is_err(), "equal temperatures");
        assert!(validate_temp_stops(&[s(60.0), s(50.0)]).is_err(), "falling temperatures");
        assert!(validate_temp_stops(&[s(-1.0), s(50.0)]).is_err());
        assert!(validate_temp_stops(&[s(50.0), s(121.0)]).is_err());
        assert!(validate_temp_stops(&[s(50.0), s(f32::NAN)]).is_err());
        let seven: Vec<_> = (0..7).map(|i| s(30.0 + i as f32 * 10.0)).collect();
        assert!(validate_temp_stops(&seven).is_err());
        assert!(validate_temp_stops(&seven[..6]).is_ok());
    }
}
