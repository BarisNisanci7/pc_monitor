//! FPS of the part of a session that was actually played. Loading screens and menus are
//! recognised by the graphics card: for a stretch of seconds it does far less than in the
//! rest of the session. Their frozen frames would otherwise dominate the 1% low.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// Seconds looked at on either side. Together the passes ignore dips shorter than five
/// seconds (a stutter is part of the game) and widen longer ones by two seconds each way
/// (the hitches around a loading screen belong to it).
const HALF: usize = 2;
const REACH: usize = HALF * 3;
/// GPU load is kept in steps of this many percent.
const STEP: f32 = 5.0;
/// Seconds without a GPU reading; always counted as play.
const UNKNOWN: u8 = u8::MAX;
/// Below this share of the session's usual (upper quartile) load a stretch is not play.
const QUIET: f32 = 0.4;
/// With less load than this there is nothing to tell the two apart by.
const MIN_USUAL: f32 = 20.0;
const MIN_FRAMES: u64 = 600;
/// From this load on the graphics card is what limits the frame rate.
const FULL: f32 = 90.0;
/// Share of the play time that one answer has to cover.
const MOSTLY: f32 = 0.6;
/// A cap is steady: hardly any second goes above it.
const ABOVE_CAP: f32 = 0.1;
const MIN_BOUND_S: u32 = 120;

/// Frame times of the seconds with the same GPU load.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Bucket {
    seconds: u32,
    frames: u64,
    ms: f64,
    /// Frame times in 0.1 ms steps → count; small whatever the session length.
    hist: BTreeMap<u16, u32>,
    /// FPS of each second → seconds; shows a frame rate cap.
    #[serde(default)]
    rates: BTreeMap<u16, u32>,
}

/// What kept the frame rate from being higher.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase", tag = "by")]
pub enum Bound {
    Gpu,
    /// The processor or the game itself; from outside they look the same.
    Cpu,
    /// V-Sync or a limit set in the game or the driver.
    Cap { fps: u16 },
    Mixed,
}

fn bound(play: &[(&u8, &Bucket)]) -> Option<Bound> {
    let total: u32 = play.iter().map(|(_, b)| b.seconds).sum();
    let known: Vec<_> = play.iter().filter(|(l, _)| **l != UNKNOWN).collect();
    let seconds: u32 = known.iter().map(|(_, b)| b.seconds).sum();
    if seconds < MIN_BOUND_S || seconds * 2 < total {
        return None;
    }
    let full: u32 = known.iter().filter(|(l, _)| **l as f32 * STEP >= FULL).map(|(_, b)| b.seconds).sum();
    let share = full as f32 / seconds as f32;
    if share >= MOSTLY {
        return Some(Bound::Gpu);
    }
    let mut rates: BTreeMap<u16, u32> = BTreeMap::new();
    for (_, b) in known.iter().filter(|(l, _)| (**l as f32 * STEP) < FULL) {
        for (fps, n) in &b.rates {
            *rates.entry(*fps).or_default() += n;
        }
    }
    let spare: u32 = rates.values().sum();
    let near = |fps: u16| rates.range(fps.saturating_sub(1)..=fps + 1).map(|(_, n)| n).sum::<u32>();
    if let Some(fps) = rates.keys().copied().max_by_key(|fps| (near(*fps), rates[fps])) {
        let above: u32 = rates.range(fps + 2 + fps / 50..).map(|(_, n)| n).sum();
        if near(fps) as f32 >= spare as f32 * MOSTLY && above as f32 <= spare as f32 * ABOVE_CAP {
            return Some(Bound::Cap { fps });
        }
    }
    Some(if share <= 1.0 - MOSTLY { Bound::Cpu } else { Bound::Mixed })
}

#[derive(Clone, Debug)]
struct Second {
    gpu: Option<f32>,
    frames: Vec<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PlayFps {
    loads: BTreeMap<u8, Bucket>,
    /// The last few seconds, still waiting for what comes after them.
    #[serde(skip)]
    window: VecDeque<Second>,
    #[serde(skip)]
    next: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Result {
    pub avg: f32,
    pub low1: f32,
    /// Seconds left out as menus and loading screens.
    pub skipped_s: u32,
    pub bound: Option<Bound>,
}

impl PlayFps {
    /// One second: GPU load and the game's own frame times (none while it is not in front).
    pub fn feed(&mut self, gpu: Option<f32>, frames: impl Iterator<Item = f32>) {
        self.window.push_back(Second { gpu: gpu.filter(|g| g.is_finite()), frames: frames.collect() });
        while self.window.len() - self.next > REACH {
            self.settle();
        }
    }

    /// Files the oldest waiting second under its load.
    fn settle(&mut self) {
        let load = self.load_at(self.next);
        let s = &mut self.window[self.next];
        if !s.frames.is_empty() {
            let b = self.loads.entry(load).or_default();
            b.seconds += 1;
            let ms: f32 = s.frames.iter().sum();
            if ms > 0.0 {
                *b.rates.entry((s.frames.len() as f32 * 1000.0 / ms).round().min(2000.0) as u16).or_default() += 1;
            }
            for f in s.frames.drain(..) {
                *b.hist.entry((f * 10.0).round().clamp(0.0, 50_000.0) as u16).or_default() += 1;
                b.frames += 1;
                b.ms += f as f64;
            }
        }
        self.next += 1;
        if self.next > REACH {
            self.window.pop_front();
            self.next -= 1;
        }
    }

    /// Load of second `i` after closing short dips and widening long ones. The passes are
    /// plain maxima and minima, so the limit can be chosen when the session is over.
    fn load_at(&self, i: usize) -> u8 {
        if self.window[i].gpu.is_none() {
            return UNKNOWN;
        }
        let last = self.window.len() - 1;
        let around = |i: usize| i.saturating_sub(HALF)..=(i + HALF).min(last);
        let high = |i: usize| around(i).map(|k| self.window[k].gpu.unwrap_or(100.0)).fold(0.0, f32::max);
        let closed = |i: usize| around(i).map(high).fold(f32::MAX, f32::min);
        let load = around(i).map(closed).fold(f32::MAX, f32::min);
        (load.clamp(0.0, 100.0) / STEP) as u8
    }

    /// Load step under which a second is not play.
    fn limit(&self) -> u8 {
        let known = || self.loads.iter().filter(|(l, _)| **l != UNKNOWN);
        let total: u32 = known().map(|(_, b)| b.seconds).sum();
        let mut above = 0;
        for (load, b) in known().rev() {
            above += b.seconds;
            if above * 4 >= total {
                let usual = *load as f32 * STEP;
                return if usual < MIN_USUAL { 0 } else { (usual * QUIET / STEP) as u8 };
            }
        }
        0
    }

    pub fn finish(&mut self) -> Option<Result> {
        while self.next < self.window.len() {
            self.settle();
        }
        let limit = self.limit();
        let (quiet, play): (Vec<_>, Vec<_>) = self.loads.iter().partition(|(l, _)| **l < limit);
        let frames: u64 = play.iter().map(|(_, b)| b.frames).sum();
        let total_ms: f64 = play.iter().map(|(_, b)| b.ms).sum();
        if frames < MIN_FRAMES || total_ms <= 0.0 {
            return None;
        }
        let mut hist: BTreeMap<u16, u64> = BTreeMap::new();
        for (_, b) in &play {
            for (step, n) in &b.hist {
                *hist.entry(*step).or_default() += *n as u64;
            }
        }
        // 1% low = average over the slowest 1% of frames, as in the benchmark.
        let want = frames.div_ceil(100);
        let (mut left, mut ms) = (want, 0f64);
        for (step, count) in hist.iter().rev() {
            let take = left.min(*count);
            ms += take as f64 * *step as f64 / 10.0;
            left -= take;
            if left == 0 {
                break;
            }
        }
        Some(Result {
            avg: (frames as f64 * 1000.0 / total_ms) as f32,
            low1: (want as f64 * 1000.0 / ms.max(0.001)) as f32,
            skipped_s: quiet.iter().map(|(_, b)| b.seconds).sum(),
            bound: bound(&play),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(p: &mut PlayFps, seconds: usize, gpu: f32) {
        for _ in 0..seconds {
            p.feed(Some(gpu), std::iter::repeat_n(6.0, 166));
        }
    }

    #[test]
    fn loading_screens_and_menus_are_left_out() {
        let mut p = PlayFps::default();
        // Menu, loading screen with frozen frames, match, loading, match.
        for _ in 0..40 {
            p.feed(Some(15.0), std::iter::repeat_n(16.7, 60));
        }
        for _ in 0..3 {
            for _ in 0..15 {
                p.feed(Some(8.0), [900.0, 80.0].into_iter());
            }
            // The screen is just gone, the card is already busy.
            p.feed(Some(90.0), [400.0, 50.0, 50.0].into_iter());
            play(&mut p, 200, 95.0);
        }
        let r = p.finish().unwrap();
        assert!((r.avg - 166.7).abs() < 1.0 && (r.low1 - 166.7).abs() < 1.0, "{r:?}");
        assert!((85..=100).contains(&r.skipped_s), "{r:?}");
    }

    #[test]
    fn stutters_in_the_match_still_count() {
        let mut p = PlayFps::default();
        for _ in 0..20 {
            play(&mut p, 20, 95.0);
            // A two-second hang: the card idles, but this is the game.
            p.feed(Some(10.0), [700.0, 300.0].into_iter());
            p.feed(Some(12.0), [700.0, 300.0].into_iter());
        }
        let r = p.finish().unwrap();
        assert_eq!(r.skipped_s, 0);
        assert!(r.low1 < 20.0, "{r:?}");
    }

    #[test]
    fn a_light_or_unreadable_graphics_card_changes_nothing() {
        for gpu in [Some(12.0), None] {
            let mut p = PlayFps::default();
            for i in 0..300 {
                p.feed(if i < 50 { gpu.map(|_| 1.0) } else { gpu }, std::iter::repeat_n(10.0, 100));
            }
            let r = p.finish().unwrap();
            assert_eq!((r.skipped_s, r.avg.round()), (0, 100.0));
        }
    }

    /// `fps` of each second, at a graphics card load.
    fn seconds(p: &mut PlayFps, gpu: Option<f32>, fps: impl Iterator<Item = u32>) {
        for f in fps {
            p.feed(gpu, std::iter::repeat_n(1000.0 / f as f32, f as usize));
        }
    }

    fn bound(gpu: Option<f32>, fps: impl Iterator<Item = u32>) -> Option<Bound> {
        let mut p = PlayFps::default();
        seconds(&mut p, gpu, fps);
        p.finish().unwrap().bound
    }

    #[test]
    fn says_what_held_the_frame_rate_back() {
        let uneven = || (0..300).map(|i| 90 + i * 7 % 40);
        assert_eq!(bound(Some(97.0), uneven()), Some(Bound::Gpu));
        assert_eq!(bound(Some(60.0), uneven()), Some(Bound::Cpu));
        assert_eq!(bound(Some(97.0), (0..300).map(|_| 60)), Some(Bound::Gpu), "a full card is the limit whatever the rate");
        // Capped at 60, with a drop now and then.
        assert_eq!(bound(Some(55.0), (0..300).map(|i| if i % 6 == 0 { 47 } else { 60 })), Some(Bound::Cap { fps: 60 }));
        // Steady most of the time, but the game can go faster: not a cap.
        assert_eq!(bound(Some(55.0), (0..300).map(|i| if i % 4 == 0 { 100 } else { 60 })), Some(Bound::Cpu));
    }

    #[test]
    fn says_nothing_without_enough_to_go_by() {
        assert_eq!(bound(None, (0..300).map(|_| 60)), None);
        assert_eq!(bound(Some(97.0), (0..60).map(|_| 60)), None);
    }

    #[test]
    fn half_and_half_is_neither() {
        let mut p = PlayFps::default();
        for _ in 0..5 {
            seconds(&mut p, Some(98.0), (0..50).map(|i| 90 + i * 7 % 40));
            seconds(&mut p, Some(70.0), (0..50).map(|i| 90 + i * 7 % 40));
        }
        assert_eq!(p.finish().unwrap().bound, Some(Bound::Mixed));
    }

    #[test]
    fn menus_do_not_count_as_a_bored_graphics_card() {
        let mut p = PlayFps::default();
        seconds(&mut p, Some(10.0), (0..300).map(|_| 60));
        seconds(&mut p, Some(98.0), (0..300).map(|i| 90 + i * 7 % 40));
        assert_eq!(p.finish().unwrap().bound, Some(Bound::Gpu));
    }

    #[test]
    fn survives_a_restart_of_the_app() {
        let mut p = PlayFps::default();
        play(&mut p, 100, 90.0);
        let mut p: PlayFps = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        play(&mut p, 100, 90.0);
        let r = p.finish().unwrap();
        assert!((r.avg - 166.7).abs() < 0.5, "{r:?}");
    }
}
