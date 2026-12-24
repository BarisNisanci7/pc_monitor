//! Trying out one fan: speed it up to find out which one it is, or measure the lowest speed it
//! starts turning at and its top speed. Measuring stops the fan for a moment, so it only runs on
//! a cool computer, never on a pump, and lets go as soon as something gets warm.

use crate::bridge::{FanControl, Poll};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What the user and the measurement know about a fan, by control id.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FanInfo {
    /// The user's own name for it; empty = the board's name.
    pub name: String,
    /// Lowest setting it starts turning at from a standstill, %; 0 = it never stops.
    pub start_percent: Option<f32>,
    pub max_rpm: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Find,
    Measure,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Find,
    /// Full speed, for the top speed.
    Top,
    /// Standing still, or trying to.
    Stop,
    /// A little faster every few seconds until it turns.
    Climb,
    /// Full speed for a moment, so that a fan left standing turns again.
    Kick,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Found,
    Measured,
    /// It did not turn at full speed either: nothing connected, or no speed signal.
    NoSpin,
    /// The setting makes no difference to its speed.
    NoControl,
    /// It stopped and did not start again, not even at full speed.
    NoRestart,
    Hot,
    Cancelled,
    /// The bridge or the fan went away.
    Lost,
}

/// What to do in this second.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub set: Option<f32>,
    pub end: Option<Outcome>,
}

/// Under this a reading counts as standing still; some boards never report a clean zero.
const STILL_RPM: f32 = 50.0;
const FIND_FOR: u32 = 8;
/// A setting this high makes a fan easier to pick out by slowing it down.
const FAST: f32 = 80.0;
const SLOWER: f32 = 40.0;
/// Seconds at full speed: at least, until it counts as not turning, and at most.
const TOP: (u32, u32, u32) = (5, 10, 15);
/// Seconds at zero: before "it never stops" can be said, and at most (big fans coast).
const STOP: (u32, u32) = (8, 30);
/// Settings tried from a standstill, and the seconds each one gets.
const CLIMB: [f32; 13] = [8.0, 12.0, 16.0, 20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 50.0, 60.0, 80.0, 100.0];
const HOLD: u32 = 4;
const LAST_HOLD: u32 = 10;
const KICK: u32 = 8;
/// Seconds in a row that count: turning again, and too warm.
const TURNING: u32 = 2;
const HOT_FOR: u32 = 3;

pub struct Test {
    pub phase: Phase,
    pub percent: f32,
    pub start_percent: Option<f32>,
    pub max_rpm: f32,
    begun: bool,
    /// Seconds in this phase (or at this setting while climbing), and the speeds read in it.
    secs: u32,
    rpms: Vec<f32>,
    turning: u32,
    hot_for: u32,
    cancelled: bool,
    /// Said once the standing fan turns again.
    after_kick: Outcome,
}

impl Test {
    /// `duty`: its setting right now.
    pub fn new(kind: Kind, duty: f32, pump: bool) -> Self {
        let (phase, percent) = match kind {
            Kind::Find if duty >= FAST && !pump => (Phase::Find, SLOWER),
            Kind::Find => (Phase::Find, 100.0),
            Kind::Measure => (Phase::Top, 100.0),
        };
        Self { phase, percent, start_percent: None, max_rpm: 0.0, begun: false, secs: 0, rpms: Vec::new(), turning: 0, hot_for: 0, cancelled: false, after_kick: Outcome::Cancelled }
    }

    /// Once a second, with the speed it turns at and whether a part is too warm.
    pub fn tick(&mut self, rpm: Option<f32>, hot: bool) -> Step {
        if !self.begun {
            self.begun = true;
            return self.go(self.phase, self.percent);
        }
        let rpm = rpm.unwrap_or(0.0);
        self.secs += 1;
        self.rpms.push(rpm);
        self.turning = if rpm >= STILL_RPM { self.turning + 1 } else { 0 };
        self.hot_for = if hot { self.hot_for + 1 } else { 0 };
        if let Some(why) = self.interrupted() {
            // Its usual setting may be enough to keep it turning, but not to start it.
            if matches!(self.phase, Phase::Stop | Phase::Climb) {
                self.after_kick = why;
                return self.go(Phase::Kick, 100.0);
            }
            return end(why);
        }
        match self.phase {
            Phase::Find if self.secs >= FIND_FOR => end(Outcome::Found),
            Phase::Top => self.top(rpm),
            Phase::Stop => self.stop(rpm),
            Phase::Climb => self.climb(),
            Phase::Kick if self.turning >= TURNING || self.secs >= KICK => end(self.after_kick),
            _ => Step::default(),
        }
    }

    /// The user does not want to wait for the end.
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    fn interrupted(&self) -> Option<Outcome> {
        // At full speed the fan only helps against the heat.
        let harmless = self.phase == Phase::Find && self.percent >= 100.0;
        match self.phase {
            Phase::Kick => None,
            _ if self.cancelled => Some(Outcome::Cancelled),
            _ => (self.hot_for >= HOT_FOR && !harmless).then_some(Outcome::Hot),
        }
    }

    fn top(&mut self, rpm: f32) -> Step {
        let (least, dead, most) = TOP;
        if rpm < STILL_RPM {
            return if self.secs >= dead { end(Outcome::NoSpin) } else { Step::default() };
        }
        if self.secs >= most || (self.secs >= least && self.steady(1, 0.02)) {
            self.max_rpm = rpm;
            return self.go(Phase::Stop, 0.0);
        }
        Step::default()
    }

    fn stop(&mut self, rpm: f32) -> Step {
        let (least, most) = STOP;
        if self.rpms.iter().rev().take(2).filter(|r| **r < STILL_RPM).count() == 2 {
            return self.go(Phase::Climb, CLIMB[0]);
        }
        if self.secs >= most || (self.secs >= least && self.steady(3, 0.05)) {
            if rpm >= self.max_rpm * 0.9 {
                return end(Outcome::NoControl);
            }
            self.start_percent = Some(0.0);
            return end(Outcome::Measured);
        }
        Step::default()
    }

    fn climb(&mut self) -> Step {
        if self.turning >= TURNING {
            self.start_percent = Some(self.percent);
            return end(Outcome::Measured);
        }
        let next = CLIMB.iter().copied().find(|p| *p > self.percent);
        // The first sign of turning gets another second to prove itself.
        if self.turning > 0 || self.secs < if next.is_some() { HOLD } else { LAST_HOLD } {
            return Step::default();
        }
        next.map_or(end(Outcome::NoRestart), |p| self.go(Phase::Climb, p))
    }

    /// The speed differs from the one `back` seconds ago by no more than this share.
    fn steady(&self, back: usize, share: f32) -> bool {
        let n = self.rpms.len();
        n > back && (self.rpms[n - 1] - self.rpms[n - 1 - back]).abs() <= self.rpms[n - 1] * share
    }

    fn go(&mut self, phase: Phase, percent: f32) -> Step {
        (self.phase, self.percent, self.secs, self.turning) = (phase, percent, 0, 0);
        self.rpms.clear();
        Step { set: Some(percent), end: None }
    }
}

fn end(outcome: Outcome) -> Step {
    Step { set: None, end: Some(outcome) }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub id: String,
    pub phase: Phase,
    pub percent: f32,
    pub rpm: Option<f32>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Ended {
    pub id: String,
    pub outcome: Outcome,
}

/// For the UI: the fan being tried out, or how the last one ended.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub running: Option<Running>,
    pub ended: Option<Ended>,
}

/// One fan at a time.
#[derive(Default)]
pub struct FanTests {
    test: Option<Test>,
    view: View,
}

impl FanTests {
    /// The fan nobody else may touch right now.
    pub fn busy(&self) -> Option<&str> {
        self.view.running.as_ref().map(|r| r.id.as_str())
    }

    pub fn view(&self) -> View {
        self.view.clone()
    }

    pub fn begin(&mut self, c: &FanControl, kind: Kind) {
        let test = Test::new(kind, c.percent.unwrap_or(0.0), c.is_pump());
        self.view = View { running: Some(Running { id: c.id.clone(), phase: test.phase, percent: test.percent, rpm: c.rpm }), ended: None };
        self.test = Some(test);
    }

    /// Ends a running test early; without one, forgets how the last one ended.
    pub fn stop(&mut self) {
        match self.test.as_mut() {
            Some(t) => t.cancel(),
            None => self.view.ended = None,
        }
    }
}

/// Measuring starts below the first temperature and ends at the second, °C.
const COOL_C: f32 = 75.0;
const WARM_C: f32 = 85.0;

/// Whether this fan may be tried out now.
pub fn check(c: &FanControl, kind: Kind, cpu: Option<f32>, gpu: Option<f32>, in_game: bool) -> Result<(), String> {
    let refused = match kind {
        Kind::Find => None,
        _ if c.is_pump() => Some("Pompa ölçülmez: durması işlemciyi hızla ısıtır"),
        _ if matches!(c.backend.as_str(), "uniwill" | "clevo") => Some("Dizüstü fanları ölçülmez: durmaları işlemciyi hızla ısıtır"),
        _ if c.rpm.is_none() => Some("Bu fan devrini bildirmiyor, ölçülemez"),
        _ if in_game => Some("Oyun sırasında fan ölçülmez"),
        _ if cpu.is_none() => Some("İşlemci sıcaklığı okunamadan fan ölçülmez"),
        _ if cpu.into_iter().chain(gpu).any(|t| t >= COOL_C) => Some("Bilgisayar şu an sıcak: ölçüm için işlemci ve ekran kartı 75°C'nin altında olmalı"),
        _ => None,
    };
    refused.map_or(Ok(()), |e| Err(e.into()))
}

pub fn start(state: &AppState, id: &str, kind: Kind) -> Result<(), String> {
    let bridge = state.bridge.state();
    let c = bridge.controls.iter().find(|c| c.id == id).ok_or("Fan bulunamadı")?;
    let (cpu, gpu, in_game) = {
        let history = state.history.lock().unwrap();
        let s = history.back();
        (s.and_then(|s| s.cpu.temp_c), s.and_then(|s| s.gpu.as_ref()?.temp_c), s.is_some_and(|s| s.game.is_some()))
    };
    check(c, kind, cpu, gpu, in_game)?;
    let mut tests = state.fan_test.lock().unwrap();
    if tests.busy().is_some() {
        return Err("Şu an başka bir fan deneniyor".into());
    }
    tests.begin(c, kind);
    Ok(())
}

/// Carries out this second of a running test. True when a result was saved with the settings.
/// The fan goes back to its preset, curve or speed in the automation, once it is not busy any more.
pub fn act(state: &AppState, poll: Option<&Poll>, cpu: Option<f32>, gpu: Option<f32>) -> bool {
    let mut tests = state.fan_test.lock().unwrap();
    let FanTests { test: slot, view } = &mut *tests;
    let (Some(test), Some(running)) = (slot.as_mut(), view.running.as_mut()) else { return false };
    let control = poll.and_then(|p| p.controls.iter().find(|c| c.id == running.id));
    let mut step = match control {
        None => end(Outcome::Lost),
        // The guard runs every fan at full speed from now on.
        Some(_) if state.guard.lock().unwrap().boost().is_some() => end(Outcome::Hot),
        Some(c) => {
            running.rpm = c.rpm;
            let blind = test.phase != Phase::Find && cpu.is_none();
            test.tick(c.rpm, blind || cpu.into_iter().chain(gpu).any(|t| t >= WARM_C))
        }
    };
    if let Some(p) = step.set {
        if state.bridge.command(&format!("set {} {p}", running.id)).is_err() {
            step = end(Outcome::Lost);
        }
    }
    (running.phase, running.percent) = (test.phase, test.percent);
    let Some(outcome) = step.end else { return false };
    let id = running.id.clone();
    let measured = (outcome == Outcome::Measured).then_some((test.start_percent, Some(test.max_rpm.round())));
    *slot = None;
    *view = View { running: None, ended: Some(Ended { id: id.clone(), outcome }) };
    drop(tests);
    let Some((start_percent, max_rpm)) = measured else { return false };
    {
        let mut settings = state.settings.lock().unwrap();
        let info = settings.fan_info.entry(id).or_default();
        (info.start_percent, info.max_rpm) = (start_percent, max_rpm);
    }
    if let Err(e) = state.save_settings() {
        crate::errlog::error(format!("fan ölçümü: {e}"));
    }
    true
}

const NAME_MAX: usize = 40;

pub fn validate(fans: &HashMap<String, FanInfo>) -> Result<(), String> {
    if fans.values().any(|f| f.name.chars().count() > NAME_MAX || f.name.chars().any(char::is_control)) {
        return Err("Fan adı en fazla 40 karakter olabilir".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measuring_is_refused_where_a_standing_fan_would_hurt() {
        let fan = |name: &str, backend: &str| FanControl { id: "f".into(), name: name.into(), backend: backend.into(), rpm: Some(900.0), percent: Some(40.0), ..Default::default() };
        let case = fan("System Fan #1", "lhm");
        let ok = |c: &FanControl, kind: Kind, cpu: Option<f32>, gpu: Option<f32>, game: bool| check(c, kind, cpu, gpu, game).is_ok();
        assert!(ok(&case, Kind::Measure, Some(50.0), Some(40.0), false));
        assert!(ok(&case, Kind::Measure, Some(50.0), None, false), "no graphics card to watch");
        assert!(!ok(&case, Kind::Measure, None, Some(40.0), false), "nobody would notice the heat");
        assert!(!ok(&case, Kind::Measure, Some(76.0), Some(40.0), false));
        assert!(!ok(&case, Kind::Measure, Some(50.0), Some(76.0), false));
        assert!(!ok(&case, Kind::Measure, Some(50.0), Some(40.0), true), "in a game");
        assert!(!ok(&fan("System Fan #5 / Pump", "lhm"), Kind::Measure, Some(50.0), None, false));
        assert!(!ok(&FanControl { label: Some("Pompa".into()), ..case.clone() }, Kind::Measure, Some(50.0), None, false), "the user calls it a pump");
        assert!(!ok(&fan("CPU Fanı", "uniwill"), Kind::Measure, Some(50.0), None, false), "a laptop's only fan");
        assert!(!ok(&FanControl { rpm: None, ..case.clone() }, Kind::Measure, Some(50.0), None, false), "no speed signal");
        // Speeding one up to find it hurts nobody.
        assert!(ok(&fan("System Fan #5 / Pump", "lhm"), Kind::Find, None, None, true));
    }

    #[test]
    fn names_have_a_sensible_length() {
        let named = |n: &str| HashMap::from([("f".to_string(), FanInfo { name: n.into(), ..Default::default() })]);
        assert!(validate(&named("Ön üst fan")).is_ok() && validate(&named("")).is_ok());
        assert!(validate(&named(&"x".repeat(41))).is_err() && validate(&named("a\nb")).is_err());
    }

    /// A fan the way it behaves: it needs more to start than to keep turning, and takes time.
    struct Fan {
        starts_at: f32,
        keeps_at: f32,
        slowest: f32,
        top: f32,
        rpm: f32,
    }

    fn fan() -> Fan {
        Fan { starts_at: 27.0, keeps_at: 15.0, slowest: 200.0, top: 1800.0, rpm: 700.0 }
    }

    impl Fan {
        fn second(&mut self, duty: f32) -> Option<f32> {
            let needs = if self.rpm > 0.0 { self.keeps_at } else { self.starts_at };
            let to = if duty >= needs { (self.top * duty / 100.0).max(self.slowest) } else { 0.0 };
            self.rpm += (to - self.rpm) * 0.6;
            if to == 0.0 && self.rpm < 60.0 {
                self.rpm = 0.0;
            }
            Some(self.rpm)
        }
    }

    struct Run {
        outcome: Outcome,
        sets: Vec<f32>,
        seconds: usize,
        still: usize,
    }

    /// Runs a test to its end; `each` may heat things up or cancel, by second.
    fn run_with(test: &mut Test, fan: &mut Fan, mut each: impl FnMut(&mut Test, &Fan, usize) -> bool) -> Run {
        let (mut sets, mut duty, mut still) = (vec![], 40.0, 0);
        for s in 0..300 {
            let hot = each(test, fan, s);
            let rpm = fan.second(duty);
            still += (rpm == Some(0.0)) as usize;
            let step = test.tick(rpm, hot);
            if let Some(p) = step.set {
                sets.push(p);
                duty = p;
            }
            if let Some(outcome) = step.end {
                return Run { outcome, sets, seconds: s, still };
            }
        }
        panic!("never ended: {sets:?}");
    }

    fn run(test: &mut Test, fan: &mut Fan) -> Run {
        run_with(test, fan, |_, _, _| false)
    }

    fn measure() -> Test {
        Test::new(Kind::Measure, 40.0, false)
    }

    #[test]
    fn measures_the_top_speed_and_the_lowest_setting_it_starts_at() {
        let (mut t, mut f) = (measure(), fan());
        let r = run(&mut t, &mut f);
        assert_eq!((r.outcome, t.start_percent), (Outcome::Measured, Some(28.0)));
        assert!((1700.0..=1800.0).contains(&t.max_rpm), "{}", t.max_rpm);
        assert_eq!(&r.sets[..2], [100.0, 0.0]);
        assert!(f.rpm > 0.0, "it turns when it is handed back");
        assert!(r.seconds < 90 && r.still < 45, "{} s, {} s still", r.seconds, r.still);
    }

    #[test]
    fn a_fan_that_never_stops_is_a_result_too() {
        let (mut t, mut f) = (measure(), Fan { keeps_at: 0.0, slowest: 400.0, ..fan() });
        assert_eq!((run(&mut t, &mut f).outcome, t.start_percent), (Outcome::Measured, Some(0.0)));
    }

    #[test]
    fn a_fan_that_ignores_its_setting_is_told_apart() {
        let (mut t, mut f) = (measure(), Fan { keeps_at: 0.0, slowest: 1800.0, ..fan() });
        let r = run(&mut t, &mut f);
        assert_eq!((r.outcome, t.start_percent), (Outcome::NoControl, None));
    }

    #[test]
    fn an_empty_header_is_never_set_to_zero() {
        let (mut t, mut f) = (measure(), Fan { starts_at: 200.0, rpm: 0.0, ..fan() });
        let r = run(&mut t, &mut f);
        assert_eq!((r.outcome, r.sets), (Outcome::NoSpin, vec![100.0]));
    }

    #[test]
    fn a_fan_that_does_not_start_again_was_given_full_speed_first() {
        let (mut t, mut f) = (measure(), Fan { starts_at: 200.0, ..fan() });
        let r = run(&mut t, &mut f);
        assert_eq!((r.outcome, r.sets.last(), t.start_percent), (Outcome::NoRestart, Some(&100.0), None));
    }

    #[test]
    fn heat_ends_it_and_the_standing_fan_is_started_first() {
        let (mut t, mut f) = (measure(), fan());
        let mut warm_since = None;
        let r = run_with(&mut t, &mut f, |_, f, s| {
            if f.rpm == 0.0 {
                warm_since.get_or_insert(s);
            }
            warm_since.is_some()
        });
        assert_eq!((r.outcome, r.sets.last()), (Outcome::Hot, Some(&100.0)));
        assert!(f.rpm > 0.0 && r.seconds - warm_since.unwrap() <= 10);
        assert_eq!(t.start_percent, None);
    }

    #[test]
    fn one_warm_reading_does_not_end_it() {
        let (mut t, mut f) = (measure(), fan());
        assert_eq!(run_with(&mut t, &mut f, |_, _, s| s % 5 == 0).outcome, Outcome::Measured);
    }

    #[test]
    fn stopping_it_by_hand_starts_a_standing_fan_too() {
        let (mut t, mut f) = (measure(), fan());
        let r = run_with(&mut t, &mut f, |t, f, _| {
            if f.rpm == 0.0 {
                t.cancel();
            }
            false
        });
        assert_eq!((r.outcome, r.sets.last()), (Outcome::Cancelled, Some(&100.0)));
        assert!(f.rpm > 0.0);
        // While it turns there is nothing to start.
        let (mut t, mut f) = (measure(), fan());
        let r = run_with(&mut t, &mut f, |t, _, s| {
            if s == 3 {
                t.cancel();
            }
            false
        });
        assert_eq!((r.outcome, r.seconds, r.sets), (Outcome::Cancelled, 3, vec![100.0]));
    }

    #[test]
    fn finding_a_fan_changes_its_speed_so_that_it_can_be_heard() {
        let sets = |duty: f32, pump: bool| {
            let r = run(&mut Test::new(Kind::Find, duty, pump), &mut fan());
            assert_eq!((r.outcome, r.seconds), (Outcome::Found, 8));
            r.sets
        };
        assert_eq!(sets(40.0, false), [100.0]);
        assert_eq!(sets(95.0, false), [40.0], "already fast: slower is what stands out");
        assert_eq!(sets(95.0, true), [100.0], "a pump is never slowed down");
    }

    #[test]
    fn finding_works_without_a_speed_signal() {
        let mut t = Test::new(Kind::Find, 40.0, false);
        let ends: Vec<_> = (0..20).filter_map(|_| t.tick(None, false).end).collect();
        assert_eq!(ends.first(), Some(&Outcome::Found));
    }
}
