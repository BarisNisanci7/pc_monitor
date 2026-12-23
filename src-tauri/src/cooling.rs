//! Cooling health: how warm the CPU and GPU get at the same power draw, week after week.
//! A slow rise means dust, a tired fan or dried-out paste. Only steady load counts, and only
//! readings with the same fan settings are compared with each other.

use crate::util::{load_json, save_json};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

/// One reading = this many seconds of steady load; its temperature is the mean of the last part.
const WINDOW: usize = 60;
const SETTLED: usize = 20;
/// First days of a group: what "normal" is.
const BASE_DAYS: u32 = 14;
const RECENT_DAYS: u32 = 7;
/// Days of history needed before anything can be said.
pub const NEED_DAYS: u32 = BASE_DAYS + RECENT_DAYS;
const MIN_BASE: u32 = 15;
const MIN_RECENT: u32 = 8;
/// Degrees over normal that are reported.
pub const WARM_C: f32 = 5.0;
const ALERT_EVERY_DAYS: u32 = 30;
const KEEP_DAYS: u32 = 400;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Cpu,
    Gpu,
}

impl Part {
    /// (lowest power that counts as load, width of a power group), W.
    fn power(self) -> (f32, f32) {
        match self {
            Part::Cpu => (25.0, 15.0),
            Part::Gpu => (40.0, 25.0),
        }
    }
}

/// All readings of one day at one load with one fan setup.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Day {
    day: u32,
    part: Part,
    setup: u32,
    group: u16,
    n: u32,
    sum: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Store {
    days: Vec<Day>,
    /// Day the user last said "cleaned": older readings no longer count.
    since: BTreeMap<String, u32>,
    alerted: BTreeMap<String, u32>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrendPoint {
    /// Days since 1970 (local).
    pub day: u32,
    pub diff_c: f32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartHealth {
    pub part: Part,
    /// "collecting" | "ok" | "warmer"
    pub state: &'static str,
    /// Now minus normal, at the same load.
    pub diff_c: Option<f32>,
    /// Days since the first reading, and how many are needed at least.
    pub days: u32,
    pub need_days: u32,
    pub readings: u32,
    /// Weekly difference from normal, oldest first.
    pub trend: Vec<TrendPoint>,
}

#[derive(Default)]
struct Window {
    setup: u32,
    v: VecDeque<(f32, f32)>,
}

#[derive(Default)]
pub struct Cooling {
    path: Option<PathBuf>,
    store: Store,
    cpu: Window,
    gpu: Window,
}

fn name(p: Part) -> String {
    match p {
        Part::Cpu => "cpu".into(),
        Part::Gpu => "gpu".into(),
    }
}

/// Local day number for a unix-ms time.
pub fn day_of(now_ms: u64, offset_ms: i64) -> u32 {
    ((now_ms as i64 + offset_ms).div_euclid(86_400_000)).max(0) as u32
}

/// Stable number for a fan setup (FNV-1a; std's hasher may change between versions).
pub fn setup_id(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

impl Cooling {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("cooling.json");
        Self { store: load_json(&path).unwrap_or_default(), path: Some(path), ..Default::default() }
    }

    fn save(&self) {
        if let Some(p) = &self.path {
            if let Err(e) = save_json(p, &self.store) {
                crate::errlog::error(format!("soğutma kaydı: {e}"));
            }
        }
    }

    /// One sample a second. Saves when a reading is complete (about once a minute under load).
    pub fn feed(&mut self, part: Part, power: Option<f32>, temp: Option<f32>, setup: u32, day: u32) {
        if self.reading(part, power, temp, setup, day) {
            self.save();
        }
    }

    fn reading(&mut self, part: Part, power: Option<f32>, temp: Option<f32>, setup: u32, day: u32) -> bool {
        let w = match part {
            Part::Cpu => &mut self.cpu,
            Part::Gpu => &mut self.gpu,
        };
        let (min, width) = part.power();
        let (Some(p), Some(t)) = (power.filter(|p| *p >= min), temp.filter(|t| *t > 0.0 && *t < 130.0)) else {
            w.v.clear();
            return false;
        };
        if w.setup != setup {
            w.v.clear();
            w.setup = setup;
        }
        w.v.push_back((p, t));
        if w.v.len() < WINDOW {
            return false;
        }
        let n = w.v.len() as f32;
        let mean = w.v.iter().map(|x| x.0).sum::<f32>() / n;
        let dev = (w.v.iter().map(|x| (x.0 - mean).powi(2)).sum::<f32>() / n).sqrt();
        if dev > (mean * 0.12).max(4.0) {
            w.v.pop_front(); // not steady yet: slide on
            return false;
        }
        let t = w.v.iter().rev().take(SETTLED).map(|x| x.1).sum::<f32>() / SETTLED as f32;
        w.v.clear();
        let group = (mean / width).round() as u16;
        match self.store.days.iter_mut().rev().find(|d| d.day == day && d.part == part && d.setup == setup && d.group == group) {
            Some(d) => {
                d.n += 1;
                d.sum += t;
            }
            None => {
                self.store.days.retain(|d| d.day + KEEP_DAYS >= day);
                self.store.days.push(Day { day, part, setup, group, n: 1, sum: t });
            }
        }
        true
    }

    pub fn health(&self, part: Part, today: u32) -> PartHealth {
        let since = self.store.since.get(&name(part)).copied().unwrap_or(0);
        let mut groups: BTreeMap<(u32, u16), Vec<&Day>> = BTreeMap::new();
        for d in self.store.days.iter().filter(|d| d.part == part && d.day >= since) {
            groups.entry((d.setup, d.group)).or_default().push(d);
        }
        let first = groups.values().flatten().map(|d| d.day).min();
        let readings = groups.values().flatten().map(|d| d.n).sum();
        // Mean over some days, if there are enough readings on at least two of them.
        let mean = |days: &[&Day], from: u32, to: u32, need: u32| -> Option<(f32, u32)> {
            let sel: Vec<_> = days.iter().filter(|d| d.day >= from && d.day < to).collect();
            let n: u32 = sel.iter().map(|d| d.n).sum();
            let distinct = sel.iter().map(|d| d.day).collect::<BTreeSet<_>>().len();
            (n >= need && distinct >= 2).then(|| (sel.iter().map(|d| d.sum).sum::<f32>() / n as f32, n))
        };
        let (mut sum, mut weight) = (0.0f32, 0.0f32);
        let mut weeks: BTreeMap<u32, (f32, f32)> = BTreeMap::new();
        for days in groups.values() {
            let start = days.iter().map(|d| d.day).min().unwrap_or(0);
            let Some((base, base_n)) = mean(days, start, start + BASE_DAYS, MIN_BASE) else { continue };
            let recent_from = (today + 1).saturating_sub(RECENT_DAYS);
            if recent_from < start + BASE_DAYS {
                continue;
            }
            for d in days {
                let w = weeks.entry(d.day / 7 * 7).or_default();
                w.0 += d.sum - base * d.n as f32;
                w.1 += d.n as f32;
            }
            if let Some((now, n)) = mean(days, recent_from, today + 1, MIN_RECENT) {
                let w = n.min(base_n) as f32;
                sum += (now - base) * w;
                weight += w;
            }
        }
        let diff_c = (weight > 0.0).then(|| sum / weight);
        PartHealth {
            part,
            state: match diff_c {
                None => "collecting",
                Some(d) if d >= WARM_C => "warmer",
                Some(_) => "ok",
            },
            diff_c,
            days: first.map(|f| today.saturating_sub(f) + 1).unwrap_or(0),
            need_days: NEED_DAYS,
            readings,
            trend: weeks.into_iter().map(|(day, (s, n))| TrendPoint { day, diff_c: s / n }).collect(),
        }
    }

    /// Parts to warn about now; each at most once a month.
    pub fn due_alerts(&mut self, today: u32) -> Vec<(Part, f32)> {
        let mut out = Vec::new();
        for part in [Part::Cpu, Part::Gpu] {
            let h = self.health(part, today);
            let quiet = self.store.alerted.get(&name(part)).is_some_and(|d| d + ALERT_EVERY_DAYS > today);
            if let (true, false, Some(d)) = (h.state == "warmer", quiet, h.diff_c) {
                self.store.alerted.insert(name(part), today);
                out.push((part, d));
            }
        }
        if !out.is_empty() {
            self.save();
        }
        out
    }

    /// "I cleaned it": what comes from now on is the new normal.
    pub fn restart(&mut self, part: Part, today: u32) {
        self.store.since.insert(name(part), today);
        self.store.alerted.remove(&name(part));
        // Today's readings are from before the cleaning.
        self.store.days.retain(|d| !(d.part == part && d.day == today));
        self.save();
    }
}

pub const TITLE: &str = "PC Monitor — soğutma zayıflıyor";

pub fn body(part: Part, diff: f32) -> String {
    match (part, crate::i18n::en()) {
        (Part::Cpu, true) => format!("The CPU runs {diff:.0}°C warmer than before at the same load. The cooler may need cleaning."),
        (Part::Gpu, true) => format!("The GPU runs {diff:.0}°C warmer than before at the same load. Its fans may need cleaning."),
        (Part::Cpu, false) => format!("İşlemci aynı yükte eskisinden {diff:.0}°C daha sıcak. Soğutucunun temizlenmesi gerekebilir."),
        (Part::Gpu, false) => format!("Ekran kartı aynı yükte eskisinden {diff:.0}°C daha sıcak. Fanlarının temizlenmesi gerekebilir."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `minutes` of steady load on one day.
    fn load(c: &mut Cooling, day: u32, watts: f32, temp: f32, setup: u32, minutes: usize) {
        for i in 0..minutes * WINDOW {
            let wobble = if i % 2 == 0 { 2.0 } else { -2.0 };
            c.reading(Part::Gpu, Some(watts + wobble), Some(temp), setup, day);
        }
    }

    #[test]
    fn a_slow_rise_is_reported_and_cleaning_starts_over() {
        let mut c = Cooling::default();
        for d in 0..10 {
            load(&mut c, 100 + d, 300.0, 65.0, 1, 3);
        }
        assert_eq!(c.health(Part::Gpu, 110).state, "collecting");
        for d in 40..45 {
            load(&mut c, 100 + d, 300.0, 72.0, 1, 3);
        }
        let h = c.health(Part::Gpu, 145);
        assert_eq!(h.state, "warmer");
        assert!((h.diff_c.unwrap() - 7.0).abs() < 0.1);
        assert!(h.trend.len() >= 2 && h.trend.last().unwrap().diff_c > 6.5);
        assert_eq!(c.health(Part::Cpu, 145).state, "collecting");
        assert_eq!(c.due_alerts(145).len(), 1);
        assert!(c.due_alerts(150).is_empty(), "once a month");
        c.restart(Part::Gpu, 146);
        assert_eq!(c.health(Part::Gpu, 146).readings, 0);
    }

    #[test]
    fn only_like_is_compared_with_like() {
        let mut c = Cooling::default();
        for d in 0..10 {
            load(&mut c, 100 + d, 150.0, 55.0, 1, 3);
        }
        // A heavier load and a quieter fan profile are hotter, but not a fault.
        for d in 40..45 {
            load(&mut c, 100 + d, 330.0, 75.0, 1, 3);
            load(&mut c, 100 + d, 150.0, 70.0, 2, 3);
        }
        assert_eq!(c.health(Part::Gpu, 145).state, "collecting");
        for d in 40..45 {
            load(&mut c, 100 + d, 150.0, 56.0, 1, 3);
        }
        let h = c.health(Part::Gpu, 145);
        assert_eq!(h.state, "ok");
        assert!((h.diff_c.unwrap() - 1.0).abs() < 0.1);
    }

    #[test]
    fn unsteady_or_idle_load_is_ignored() {
        let mut c = Cooling::default();
        for i in 0..600 {
            c.reading(Part::Gpu, Some(if i / 10 % 2 == 0 { 100.0 } else { 300.0 }), Some(60.0), 1, 100);
            c.reading(Part::Cpu, Some(12.0), Some(45.0), 1, 100);
        }
        assert!(c.store.days.is_empty());
    }
}
