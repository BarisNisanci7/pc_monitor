//! Cooling guard: notices a fan or pump that stopped turning, and asks for every fan at full
//! speed (and, if the user wants it, a shutdown) while a part stays critically hot.
//! Decides only; automation.rs sends the commands and the notifications.

use crate::bridge::Poll;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

pub const TITLE_STOPPED: &str = "PC Monitor — fan durdu";
pub const TITLE_CRITICAL: &str = "PC Monitor — kritik sıcaklık";

/// Seconds without a turn before a fan counts as stopped.
const STILL_FOR: u32 = 10;
/// Seconds between two notifications about a pump or CPU fan that is still stopped.
const REMIND_EVERY: u32 = 120;
/// Seconds over the limit before the fans go up, and well under it before they come down.
const HOT_FOR: u32 = 5;
const COOL_FOR: u32 = 15;
/// Degrees every part has to be under its limit before the fans come down.
const COOL_BY_C: f32 = 10.0;
/// Seconds between two notifications about critical heat.
const NOTIFY_EVERY: u32 = 300;
/// Seconds Windows waits before it shuts down, so that it can still be called off.
const SHUTDOWN_DELAY_S: u32 = 60;
/// No part survives this; a sensor that says so is wrong.
const IMPOSSIBLE_C: f32 = 125.0;
/// Graphics cards stop their own fans while they are cooler than this.
const CARD_REST_BELOW_C: f32 = 65.0;
/// Seconds of turning after which a warning about a fan is over.
const TURNING_AGAIN: usize = 5;
/// Seconds a fan has to turn before its speed setting counts as one it turns at.
const SETTLE: usize = 20;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GuardConfig {
    /// Warn when a fan or pump that was turning stops.
    pub fan_alert: bool,
    /// Fans (control or sensor ids) not to warn about.
    pub ignored_fans: Vec<String>,
    /// Every fan at 100 % while a part is critically hot.
    pub boost: bool,
    /// Critical temperatures, °C; 0 = that part is not watched.
    pub cpu_c: f32,
    pub gpu_c: f32,
    /// Shut the computer down when it stays critical for `shutdown_minutes`.
    pub shutdown: bool,
    pub shutdown_minutes: u32,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self { fan_alert: true, ignored_fans: Vec::new(), boost: true, cpu_c: 95.0, gpu_c: 88.0, shutdown: false, shutdown_minutes: 2 }
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Cpu,
    Gpu,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StoppedFan {
    pub id: String,
    pub name: String,
    pub pump: bool,
    /// Cools the processor, going by the board's name for it.
    #[serde(skip)]
    pub cpu: bool,
}

/// What the window shows.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GuardView {
    pub stopped: Vec<StoppedFan>,
    /// The part the fans are at full speed for.
    pub boosting: Option<Part>,
    pub shutting_down: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Stopped(StoppedFan),
    Critical(Part, f32),
    Shutdown(Part),
    CancelShutdown,
}

/// How one fan has behaved so far.
#[derive(Default)]
struct Watch {
    /// Speed settings of the latest seconds in which it was turning without a break.
    turning: VecDeque<f32>,
    /// Lowest setting it is known to turn at.
    turns_at: Option<f32>,
    /// Seconds it has been still although it should turn.
    still: u32,
    said_at: u32,
}

/// One fan in this second's readings.
struct Reading {
    fan: StoppedFan,
    rpm: f32,
    duty: f32,
    /// Standing still is normal right now.
    may_rest: bool,
}

fn readings(poll: &Poll, gpu: Option<f32>) -> Vec<Reading> {
    let mut out = Vec::new();
    for c in &poll.controls {
        let pump = c.is_pump();
        // A pump never has a reason to stop, whatever its setting says.
        let (Some(rpm), Some(duty)) = (c.rpm, if pump { Some(100.0) } else { c.percent }) else { continue };
        let on_card = format!("{} {} {}", c.id, c.name, c.hardware).to_lowercase().contains("gpu");
        let may_rest = on_card && !pump && gpu.is_none_or(|t| t < CARD_REST_BELOW_C);
        out.push(Reading { fan: StoppedFan { id: c.id.clone(), name: c.shown_name().to_string(), pump, cpu: is_cpu(&c.name) }, rpm, duty, may_rest });
    }
    // Without a control nobody knows whether a fan is meant to stand still, except for a pump.
    let taken = |id: &str| poll.controls.iter().any(|c| c.fan_sensor_id.as_deref() == Some(id));
    for s in poll.sensors.iter().filter(|s| s.kind == "Fan" && is_pump(&s.name) && !taken(&s.id)) {
        let Some(rpm) = s.value else { continue };
        out.push(Reading { fan: StoppedFan { id: s.id.clone(), name: s.name.clone(), pump: true, cpu: false }, rpm, duty: 100.0, may_rest: false });
    }
    out
}

/// Worth repeating: without these the processor overheats within a minute or two.
fn vital(f: &StoppedFan) -> bool {
    f.pump || f.cpu
}

fn is_cpu(name: &str) -> bool {
    name.to_lowercase().contains("cpu")
}

#[derive(Default)]
pub struct Guard {
    now: u32,
    fans: HashMap<String, Watch>,
    stopped: Vec<StoppedFan>,
    /// Warnings the user closed, until that fan turns again.
    closed: HashSet<String>,
    hot_for: u32,
    cool_for: u32,
    critical: Option<Part>,
    boosting: bool,
    notified_at: Option<u32>,
    /// Seconds spent at the limit since it became critical.
    at_limit: u32,
    shutting_down: bool,
    declined: bool,
    /// Settings that fans were measured to start turning at.
    starts_at: HashMap<String, f32>,
    /// The fan being tried out: it stands still on purpose.
    trying: Option<String>,
}

impl Guard {
    /// Once a second. `poll` None = the sensor bridge is not running.
    pub fn tick(&mut self, cfg: &GuardConfig, poll: Option<&Poll>, cpu: Option<f32>, gpu: Option<f32>) -> Vec<Event> {
        let Some(poll) = poll else {
            let pending = self.shutting_down;
            *self = Self::default();
            return if pending { vec![Event::CancelShutdown] } else { Vec::new() };
        };
        self.now += 1;
        let mut events = self.watch_fans(cfg, &readings(poll, gpu));
        self.watch_heat(cfg, !poll.controls.is_empty(), cpu, gpu, &mut events);
        events
    }

    fn watch_fans(&mut self, cfg: &GuardConfig, now: &[Reading]) -> Vec<Event> {
        let mut events = Vec::new();
        for r in now {
            let w = self.fans.entry(r.fan.id.clone()).or_default();
            if self.trying.as_ref() == Some(&r.fan.id) {
                w.still = 0;
                w.turning.clear();
                continue;
            }
            if r.rpm > 0.0 {
                w.still = 0;
                w.turning.push_back(r.duty);
                if w.turning.len() >= TURNING_AGAIN {
                    self.stopped.retain(|f| f.id != r.fan.id);
                    self.closed.remove(&r.fan.id);
                }
                // The highest setting of the window, because a fan coasts on after being slowed.
                if w.turning.len() > SETTLE {
                    w.turning.pop_front();
                    let held = w.turning.iter().copied().fold(0.0, f32::max);
                    w.turns_at = Some(w.turns_at.map_or(held, |t| t.min(held)));
                }
                continue;
            }
            w.turning.clear();
            let measured = self.starts_at.get(&r.fan.id).is_some_and(|t| r.duty >= *t);
            let should_turn = !r.may_rest && (measured || w.turns_at.is_some_and(|t| r.duty >= t - 1.0));
            w.still = if should_turn { w.still + 1 } else { 0 };
            if w.still < STILL_FOR || !cfg.fan_alert || self.closed.contains(&r.fan.id) || cfg.ignored_fans.contains(&r.fan.id) {
                continue;
            }
            let known = self.stopped.iter().any(|f| f.id == r.fan.id);
            if !known {
                self.stopped.push(r.fan.clone());
            }
            if !known || (vital(&r.fan) && self.now - w.said_at >= REMIND_EVERY) {
                w.said_at = self.now;
                events.push(Event::Stopped(r.fan.clone()));
            }
        }
        self.stopped.retain(|f| cfg.fan_alert && !cfg.ignored_fans.contains(&f.id) && now.iter().any(|r| r.fan.id == f.id));
        events
    }

    fn watch_heat(&mut self, cfg: &GuardConfig, fans: bool, cpu: Option<f32>, gpu: Option<f32>, events: &mut Vec<Event>) {
        // Degrees over the limit, per watched part; an impossible reading counts as none.
        let over = |part: Part, temp: Option<f32>, limit: f32| temp.filter(|t| limit > 0.0 && *t < IMPOSSIBLE_C).map(|t| (part, t, t - limit));
        let parts: Vec<_> = [over(Part::Cpu, cpu, cfg.cpu_c), over(Part::Gpu, gpu, cfg.gpu_c)].into_iter().flatten().collect();
        let hot = parts.iter().find(|p| p.2 >= 0.0);
        let all_below = |by: f32| parts.iter().all(|p| p.2 < -by);

        self.hot_for = if hot.is_some() { self.hot_for + 1 } else { 0 };
        self.cool_for = if all_below(COOL_BY_C) { self.cool_for + 1 } else { 0 };
        if self.critical.is_none() && self.hot_for >= HOT_FOR {
            self.critical = hot.map(|p| p.0);
            self.at_limit = 0;
            self.declined = false;
        } else if self.cool_for >= COOL_FOR {
            self.critical = None;
        }

        let boosting = cfg.boost && fans && self.critical.is_some();
        if boosting && !self.boosting && self.notified_at.is_none_or(|t| self.now - t >= NOTIFY_EVERY) {
            if let Some((part, temp, _)) = hot {
                self.notified_at = Some(self.now);
                events.push(Event::Critical(*part, *temp));
            }
        }
        self.boosting = boosting;

        // A reading held at the limit wobbles around it by a degree or so.
        self.at_limit = if self.critical.is_some() && !all_below(2.0) { self.at_limit + 1 } else { 0 };
        if self.shutting_down {
            if !cfg.shutdown || all_below(5.0) {
                self.shutting_down = false;
                self.at_limit = 0;
                events.push(Event::CancelShutdown);
            }
        } else if let Some(part) = self.critical.filter(|_| cfg.shutdown && !self.declined && self.at_limit >= cfg.shutdown_minutes * 60) {
            self.shutting_down = true;
            events.push(Event::Shutdown(part));
        }
    }

    /// The part all fans should run flat out for.
    pub fn boost(&self) -> Option<Part> {
        self.critical.filter(|_| self.boosting)
    }

    pub fn view(&self) -> GuardView {
        GuardView { stopped: self.stopped.clone(), boosting: self.boost(), shutting_down: self.shutting_down }
    }

    /// The user closed the warning about a fan.
    pub fn close(&mut self, id: &str) {
        self.stopped.retain(|f| f.id != id);
        self.closed.insert(id.to_string());
    }

    /// The user does not want the shutdown; true when one was pending.
    pub fn decline_shutdown(&mut self) -> bool {
        self.declined |= self.shutting_down;
        std::mem::take(&mut self.shutting_down)
    }
}

/// Title and text of the notification for an event; None = nothing to say.
pub fn message(e: &Event, en: bool) -> Option<(&'static str, String)> {
    let part = |p: &Part| match (p, en) {
        (Part::Cpu, true) => "CPU",
        (Part::Gpu, true) => "GPU",
        (Part::Cpu, false) => "İşlemci",
        (Part::Gpu, false) => "Ekran kartı",
    };
    Some(match e {
        Event::Stopped(f) => {
            let name = crate::i18n::tr(&f.name);
            let body = match (f.pump, en) {
                (true, true) => format!("{name} is not turning. The liquid cooling may have stopped: save your work and shut the computer down."),
                (true, false) => format!("{name} dönmüyor. Sıvı soğutma durmuş olabilir: işinizi kaydedip bilgisayarı kapatın."),
                (false, true) => format!("{name} was turning and has stopped. Check its cable and whether something is blocking it."),
                (false, false) => format!("{name} dönüyordu, durdu. Kablosunu ve bir şeye takılıp takılmadığını kontrol edin."),
            };
            (TITLE_STOPPED, body)
        }
        Event::Critical(p, t) if en => (TITLE_CRITICAL, format!("{} {t:.0}°C. All fans run at 100% until it cools down.", part(p))),
        Event::Critical(p, t) => (TITLE_CRITICAL, format!("{} {t:.0}°C. Soğuyana kadar bütün fanlar %100'de çalışacak.", part(p))),
        Event::Shutdown(p) if en => {
            (TITLE_CRITICAL, format!("{} is still critically hot. The computer shuts down in {SHUTDOWN_DELAY_S} seconds; cancel it in PC Monitor.", part(p)))
        }
        Event::Shutdown(p) => {
            (TITLE_CRITICAL, format!("{} hâlâ kritik sıcaklıkta. Bilgisayar {SHUTDOWN_DELAY_S} saniye içinde kapanacak; PC Monitor'den iptal edebilirsiniz.", part(p)))
        }
        Event::CancelShutdown => return None,
    })
}

fn shutdown_exe(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(crate::update::system32("shutdown.exe"))
        .args(args)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("shutdown.exe: {}", out.status))
}

/// Asks Windows to shut down in a minute; it shows its own notice with this text.
fn plan_shutdown(text: &str) -> Result<(), String> {
    shutdown_exe(&["/s", "/t", &SHUTDOWN_DELAY_S.to_string(), "/c", text])
}

pub fn cancel_shutdown() -> Result<(), String> {
    shutdown_exe(&["/a"]).map_err(|e| format!("Kapatma iptal edilemedi: {e}"))
}

/// What the guard makes of this second.
pub(crate) fn watch(state: &crate::state::AppState, poll: Option<&Poll>, cpu: Option<f32>, gpu: Option<f32>) -> Vec<Event> {
    let (cfg, starts_at) = {
        let s = state.settings.lock().unwrap();
        (s.guard.clone(), s.fan_info.iter().filter_map(|(id, f)| Some((id.clone(), f.start_percent?))).collect())
    };
    let trying = state.fan_test.lock().unwrap().busy().map(str::to_string);
    let mut guard = state.guard.lock().unwrap();
    (guard.starts_at, guard.trying) = (starts_at, trying);
    guard.tick(&cfg, poll, cpu, gpu)
}

/// Carries out what the guard decided this second. `notify` shows a notification.
pub fn act(state: &crate::state::AppState, poll: Option<&Poll>, cpu: Option<f32>, gpu: Option<f32>, notify: &mut dyn FnMut(&str, String)) -> GuardView {
    let events = watch(state, poll, cpu, gpu);
    for e in &events {
        let said = message(e, crate::i18n::en());
        if let Some((_, body)) = &said {
            crate::errlog::error(format!("soğutma koruması: {body}"));
        }
        let done = match (e, &said) {
            (Event::Shutdown(_), Some((_, body))) => plan_shutdown(body),
            (Event::CancelShutdown, _) => cancel_shutdown(),
            _ => Ok(()),
        };
        if let Err(problem) = done {
            crate::errlog::error(problem);
            // Do not announce a shutdown that is not coming.
            if state.guard.lock().unwrap().decline_shutdown() {
                continue;
            }
        }
        if let Some((title, body)) = said {
            notify(title, body);
        }
        // With notifications off (a setting for games does that) the urgent ones are at least heard.
        let urgent = matches!(e, Event::Shutdown(_)) || matches!(e, Event::Stopped(f) if vital(f));
        if urgent && crate::toasts::get() == 0 {
            use windows_sys::Win32::{System::Diagnostics::Debug::MessageBeep, UI::WindowsAndMessaging::MB_ICONERROR};
            unsafe { MessageBeep(MB_ICONERROR) };
        }
    }
    state.guard.lock().unwrap().view()
}

/// A liquid-cooling pump, or a header made for one ("System Fan #5 / Pump").
pub fn is_pump(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("pump") || name.contains("pompa")
}

pub fn validate(cfg: &GuardConfig) -> Result<(), String> {
    let ok = |c: f32| c == 0.0 || (70.0..=110.0).contains(&c);
    if !ok(cfg.cpu_c) || !ok(cfg.gpu_c) {
        return Err("Kritik sıcaklık 70 ile 110 °C arasında olmalı (0 = kapalı)".into());
    }
    if !(1..=30).contains(&cfg.shutdown_minutes) {
        return Err("Kapatma süresi 1 ile 30 dakika arasında olmalı".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{FanControl, Sensor};

    fn fan(id: &str, name: &str, rpm: f32, percent: f32) -> FanControl {
        FanControl { id: id.into(), hardware: "ITE IT8696E".into(), name: name.into(), percent: Some(percent), rpm: Some(rpm), ..Default::default() }
    }

    fn with(controls: Vec<FanControl>) -> Poll {
        Poll { controls, ..Default::default() }
    }

    fn case(rpm: f32, percent: f32) -> Poll {
        with(vec![fan("f1", "System Fan #1", rpm, percent)])
    }

    /// `n` seconds of the same readings at a cool temperature; the names reported as stopped.
    fn run(g: &mut Guard, cfg: &GuardConfig, poll: &Poll, n: usize) -> Vec<String> {
        run_at(g, cfg, poll, n, 40.0)
    }

    fn run_at(g: &mut Guard, cfg: &GuardConfig, poll: &Poll, n: usize, gpu: f32) -> Vec<String> {
        (0..n)
            .flat_map(|_| g.tick(cfg, Some(poll), Some(50.0), Some(gpu)))
            .filter_map(|e| if let Event::Stopped(f) = e { Some(f.name) } else { None })
            .collect()
    }

    /// `n` seconds at these temperatures with one fan that can be controlled.
    fn heat(g: &mut Guard, cfg: &GuardConfig, n: usize, cpu: f32, gpu: f32) -> Vec<Event> {
        let poll = case(900.0, 40.0);
        (0..n).flat_map(|_| g.tick(cfg, Some(&poll), Some(cpu), Some(gpu))).collect()
    }

    #[test]
    fn a_fan_that_stops_at_a_speed_it_was_turning_at_is_reported_once() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        assert!(run(&mut g, &cfg, &case(900.0, 40.0), 60).is_empty());
        assert_eq!(run(&mut g, &cfg, &case(0.0, 40.0), 600), ["System Fan #1"]);
        assert_eq!(g.view().stopped.len(), 1);
    }

    #[test]
    fn a_header_with_nothing_connected_stays_quiet() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        assert!(run(&mut g, &cfg, &case(0.0, 40.0), 600).is_empty());
    }

    #[test]
    fn a_short_gap_in_the_readings_stays_quiet() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        for _ in 0..5 {
            assert!(run(&mut g, &cfg, &case(900.0, 40.0), 60).is_empty());
            assert!(run(&mut g, &cfg, &case(0.0, 40.0), STILL_FOR as usize - 1).is_empty());
        }
    }

    #[test]
    fn a_fan_slowed_until_it_stops_is_fine_until_it_should_turn_again() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        run(&mut g, &cfg, &case(900.0, 45.0), 60);
        // Told to run slower than it ever has: it coasts for a few seconds, then stops.
        assert!(run(&mut g, &cfg, &case(300.0, 20.0), 6).is_empty());
        assert!(run(&mut g, &cfg, &case(0.0, 20.0), 300).is_empty());
        assert_eq!(run(&mut g, &cfg, &case(0.0, 45.0), 30), ["System Fan #1"]);
    }

    #[test]
    fn graphics_card_fans_may_rest_while_the_card_is_cool() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        let card = |rpm: f32| with(vec![FanControl { hardware: "NVIDIA GeForce RTX 5080".into(), ..fan("/gpu-nvidia/0/control/1", "GPU Fan 1", rpm, 30.0) }]);
        run_at(&mut g, &cfg, &card(1200.0), 60, 70.0);
        assert!(run_at(&mut g, &cfg, &card(0.0), 300, 45.0).is_empty());
        assert_eq!(run_at(&mut g, &cfg, &card(0.0), 60, 75.0), ["GPU Fan 1"]);
    }

    #[test]
    fn a_pump_is_watched_even_when_its_speed_cannot_be_set() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        let tach = |rpm: f32| {
            let s = |id: &str, name: &str| Sensor { id: id.into(), name: name.into(), kind: "Fan".into(), value: Some(rpm), ..Default::default() };
            // A power supply's fan stops by itself, and there is no telling why.
            Poll { sensors: vec![s("p", "Pump"), s("psu", "Fan")], ..Default::default() }
        };
        run(&mut g, &cfg, &tach(2800.0), 60);
        let said = run(&mut g, &cfg, &tach(0.0), 30);
        assert_eq!(said, ["Pump"]);
        assert!(g.view().stopped[0].pump);
    }

    #[test]
    fn a_stopped_pump_or_cpu_fan_is_repeated_until_the_warning_is_closed() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        let pump = |rpm: f32| with(vec![fan("f5", "System Fan #5 / Pump", rpm, 100.0)]);
        run(&mut g, &cfg, &pump(2800.0), 60);
        assert_eq!(run(&mut g, &cfg, &pump(0.0), 10 + 2 * REMIND_EVERY as usize).len(), 3);
        g.close("f5");
        assert!(g.view().stopped.is_empty());
        assert!(run(&mut g, &cfg, &pump(0.0), 600).is_empty());
    }

    #[test]
    fn a_fan_that_turns_again_clears_its_warning_and_can_be_reported_again() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        run(&mut g, &cfg, &case(900.0, 40.0), 60);
        run(&mut g, &cfg, &case(0.0, 40.0), 30);
        g.close("f1");
        run(&mut g, &cfg, &case(900.0, 40.0), 60);
        assert!(g.view().stopped.is_empty());
        assert_eq!(run(&mut g, &cfg, &case(0.0, 40.0), 30), ["System Fan #1"]);
        run(&mut g, &cfg, &case(900.0, 40.0), 60);
        assert!(g.view().stopped.is_empty(), "gone without being closed");
    }

    #[test]
    fn ignored_fans_and_a_switched_off_alert_stay_quiet() {
        for cfg in [GuardConfig { ignored_fans: vec!["f1".into()], ..Default::default() }, GuardConfig { fan_alert: false, ..Default::default() }] {
            let mut g = Guard::default();
            run(&mut g, &cfg, &case(900.0, 40.0), 60);
            assert!(run(&mut g, &cfg, &case(0.0, 40.0), 60).is_empty());
            assert!(g.view().stopped.is_empty());
        }
        // Ignoring a fan takes the warning that is already up away.
        let mut g = Guard::default();
        run(&mut g, &GuardConfig::default(), &case(900.0, 40.0), 60);
        run(&mut g, &GuardConfig::default(), &case(0.0, 40.0), 30);
        run(&mut g, &GuardConfig { ignored_fans: vec!["f1".into()], ..Default::default() }, &case(0.0, 40.0), 1);
        assert!(g.view().stopped.is_empty());
    }

    #[test]
    fn a_lost_bridge_ends_what_was_shown() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        run(&mut g, &cfg, &case(900.0, 40.0), 60);
        run(&mut g, &cfg, &case(0.0, 40.0), 30);
        heat(&mut g, &cfg, 30, 97.0, 50.0);
        g.tick(&cfg, None, Some(97.0), Some(50.0));
        assert_eq!(g.view(), GuardView::default());
        assert_eq!(g.boost(), None);
    }

    #[test]
    fn staying_critical_asks_for_full_speed_until_it_has_cooled_down() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        assert!(heat(&mut g, &cfg, HOT_FOR as usize - 1, 96.0, 50.0).is_empty(), "a spike is not enough");
        assert_eq!(g.boost(), None);
        assert_eq!(heat(&mut g, &cfg, 1, 96.0, 50.0), [Event::Critical(Part::Cpu, 96.0)]);
        assert_eq!(g.boost(), Some(Part::Cpu));
        // Just under the limit is not cool yet.
        heat(&mut g, &cfg, 300, 90.0, 50.0);
        assert_eq!(g.boost(), Some(Part::Cpu));
        heat(&mut g, &cfg, COOL_FOR as usize - 1, 70.0, 50.0);
        assert_eq!(g.boost(), Some(Part::Cpu));
        heat(&mut g, &cfg, 1, 70.0, 50.0);
        assert_eq!(g.boost(), None);
        // The card has a limit of its own.
        assert_eq!(heat(&mut g, &cfg, 600, 60.0, 89.0), [Event::Critical(Part::Gpu, 89.0)]);
        assert_eq!(g.boost(), Some(Part::Gpu));
    }

    #[test]
    fn going_critical_again_soon_after_does_not_notify_again() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        assert_eq!(heat(&mut g, &cfg, 20, 96.0, 50.0).len(), 1);
        heat(&mut g, &cfg, 30, 60.0, 50.0);
        assert!(heat(&mut g, &cfg, 20, 96.0, 50.0).is_empty());
        assert_eq!(g.boost(), Some(Part::Cpu), "the fans still go up");
        heat(&mut g, &cfg, NOTIFY_EVERY as usize, 60.0, 50.0);
        assert_eq!(heat(&mut g, &cfg, 20, 96.0, 50.0).len(), 1);
    }

    #[test]
    fn an_impossible_reading_is_not_heat() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        assert!(heat(&mut g, &cfg, 60, 255.0, 50.0).is_empty());
        assert_eq!(g.boost(), None);
    }

    #[test]
    fn switched_off_it_leaves_the_fans_alone() {
        let off = GuardConfig { boost: false, ..Default::default() };
        let no_cpu = GuardConfig { cpu_c: 0.0, ..Default::default() };
        for cfg in [&off, &no_cpu] {
            let mut g = Guard::default();
            assert!(heat(&mut g, cfg, 60, 99.0, 50.0).is_empty());
            assert_eq!(g.boost(), None);
        }
        // Switched off while the fans are up: they come down right away.
        let mut g = Guard::default();
        heat(&mut g, &GuardConfig::default(), 60, 99.0, 50.0);
        heat(&mut g, &off, 1, 99.0, 50.0);
        assert_eq!(g.boost(), None);
    }

    #[test]
    fn without_a_fan_to_control_there_is_no_boost() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        for _ in 0..60 {
            assert!(g.tick(&cfg, Some(&Poll::default()), Some(99.0), None).is_empty());
        }
        assert_eq!(g.boost(), None);
    }

    #[test]
    fn shutdown_is_off_unless_asked_for() {
        let (mut g, cfg) = (Guard::default(), GuardConfig::default());
        assert!(!heat(&mut g, &cfg, 3600, 99.0, 50.0).iter().any(|e| matches!(e, Event::Shutdown(_))));
    }

    #[test]
    fn staying_critical_shuts_down_after_the_set_time_and_cooling_cancels_it() {
        let cfg = GuardConfig { shutdown: true, shutdown_minutes: 2, ..Default::default() };
        let mut g = Guard::default();
        let early = heat(&mut g, &cfg, HOT_FOR as usize + 118, 97.0, 50.0);
        assert!(!early.iter().any(|e| matches!(e, Event::Shutdown(_))), "{early:?}");
        assert_eq!(heat(&mut g, &cfg, 10, 97.0, 50.0), [Event::Shutdown(Part::Cpu)]);
        assert!(g.view().shutting_down);
        assert_eq!(heat(&mut g, &cfg, 10, 85.0, 50.0), [Event::CancelShutdown]);
        assert!(!g.view().shutting_down);
    }

    #[test]
    fn a_break_from_the_heat_starts_the_shutdown_clock_again() {
        let cfg = GuardConfig { shutdown: true, shutdown_minutes: 1, ..Default::default() };
        let mut g = Guard::default();
        for _ in 0..10 {
            let mut events = heat(&mut g, &cfg, 40, 97.0, 50.0);
            events.extend(heat(&mut g, &cfg, 5, 88.0, 50.0));
            assert!(!events.iter().any(|e| matches!(e, Event::Shutdown(_))), "{events:?}");
        }
    }

    #[test]
    fn a_declined_shutdown_does_not_come_back_in_the_same_spell() {
        let cfg = GuardConfig { shutdown: true, shutdown_minutes: 1, ..Default::default() };
        let mut g = Guard::default();
        assert!(!g.decline_shutdown(), "nothing pending");
        heat(&mut g, &cfg, 120, 97.0, 50.0);
        assert!(g.decline_shutdown());
        assert!(!g.view().shutting_down);
        assert!(heat(&mut g, &cfg, 1200, 97.0, 50.0).is_empty());
        // Cooled down and hot again: a new spell.
        heat(&mut g, &cfg, 60, 60.0, 50.0);
        assert!(heat(&mut g, &cfg, 120, 97.0, 50.0).contains(&Event::Shutdown(Part::Cpu)));
    }

    #[test]
    fn losing_the_sensors_or_the_setting_cancels_a_pending_shutdown() {
        let on = GuardConfig { shutdown: true, shutdown_minutes: 1, ..Default::default() };
        let mut g = Guard::default();
        heat(&mut g, &on, 120, 97.0, 50.0);
        assert_eq!(g.tick(&on, None, None, None), [Event::CancelShutdown]);
        heat(&mut g, &on, 120, 97.0, 50.0);
        assert_eq!(heat(&mut g, &GuardConfig::default(), 1, 97.0, 50.0), [Event::CancelShutdown]);
    }

    #[test]
    fn notifications_say_what_happened_and_what_to_do_in_both_languages() {
        let fan = |name: &str| Event::Stopped(StoppedFan { id: "f".into(), name: name.into(), pump: is_pump(name), cpu: is_cpu(name) });
        let text = |e: &Event, en: bool| message(e, en).unwrap().1;
        for en in [false, true] {
            // A pump needs a different reaction from a case fan.
            assert!(text(&fan("AIO Pump"), en).contains("AIO Pump"));
            assert!(text(&fan("System Fan #1"), en).contains("System Fan #1"));
            assert!(text(&Event::Critical(Part::Gpu, 91.6), en).contains("92°C"));
            assert!(text(&Event::Shutdown(Part::Cpu), en).contains(&SHUTDOWN_DELAY_S.to_string()));
            assert!(message(&Event::CancelShutdown, en).is_none());
        }
        assert!(text(&fan("AIO Pump"), false).contains("bilgisayarı kapatın") && !text(&fan("System Fan #1"), false).contains("kapatın"));
        assert!(text(&fan("AIO Pump"), true).contains("shut the computer down"));
        assert!(text(&Event::Critical(Part::Cpu, 96.0), false).starts_with("İşlemci") && text(&Event::Critical(Part::Cpu, 96.0), true).starts_with("CPU"));
    }

    #[test]
    fn pump_headers_are_known_by_name() {
        for name in ["System Fan #5 / Pump", "CPU Pump", "Water Pump+", "AIO PUMP", "Waterpump"] {
            assert!(is_pump(name), "{name}");
        }
        assert!(!is_pump("CPU Fan") && !is_pump("System Fan #1"));
    }

    #[test]
    fn only_sensible_limits_are_accepted() {
        let d = GuardConfig::default();
        assert!(validate(&d).is_ok());
        assert!(validate(&GuardConfig { cpu_c: 0.0, gpu_c: 0.0, ..d.clone() }).is_ok());
        for bad in [
            GuardConfig { cpu_c: 40.0, ..d.clone() },
            GuardConfig { gpu_c: 200.0, ..d.clone() },
            GuardConfig { cpu_c: f32::NAN, ..d.clone() },
            GuardConfig { shutdown_minutes: 0, ..d.clone() },
            GuardConfig { shutdown_minutes: 90, ..d.clone() },
        ] {
            assert!(validate(&bad).is_err(), "{bad:?}");
        }
    }
}
