//! The one way lighting commands reach the bridge. Fixed colours go out at once; the
//! temperature mode glides: a small thread moves the colour toward its target ~20 times
//! a second, a share of the remaining distance each step (exponential follow), so a
//! target that keeps moving is chased without the stop-and-go of restarting a fade. Holding the lock while sending keeps a fixed colour from being
//! overwritten by a fade step that was already on its way.

use crate::bridge::Bridge;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a glide across the whole colour range takes to settle (tests wait this long).
#[cfg_attr(not(test), allow(dead_code))]
pub const GLIDE_SETTLE_MS: u64 = 3000;
/// Time constant of the exponential follow.
const GLIDE_TAU_S: f32 = 0.8;
/// Least speed (colour units a second) so the last few units do not crawl.
const GLIDE_MIN_SPEED: f32 = 40.0;
/// One breath in or out (a full breath is twice this).
pub const BREATH_MS: u64 = 2500;
/// How far a breath dims: the colour drops to this share of itself.
pub const BREATH_LOW: f32 = 0.06;
const STEP: Duration = Duration::from_millis(50);

/// A fade from `from` to `to` starting at `started` (pure; unit-tested).
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub started: Instant,
    pub ms: u64,
}

impl Fade {
    /// Colour `elapsed` into the fade and whether it has arrived.
    pub fn at(&self, elapsed: Duration) -> ([f32; 3], bool) {
        let x = (elapsed.as_secs_f32() / (self.ms.max(1) as f32 / 1000.0)).clamp(0.0, 1.0);
        let k = x * x * (3.0 - 2.0 * x); // smoothstep: slow start, slow end
        let mut c = [0.0; 3];
        for i in 0..3 {
            c[i] = self.from[i] + (self.to[i] - self.from[i]) * k;
        }
        (c, x >= 1.0)
    }
}

/// One glide step of `dt` seconds from `from` toward `to` (pure; unit-tested). All channels
/// move by the same share, so the colour travels in a straight line and keeps its hue path.
pub fn chase(from: [f32; 3], to: [f32; 3], dt: f32) -> ([f32; 3], bool) {
    let dist = (0..3).map(|i| (to[i] - from[i]).abs()).fold(0.0, f32::max);
    if dist < 0.01 {
        return (to, true);
    }
    let share = (1.0 - (-dt / GLIDE_TAU_S).exp()).max(GLIDE_MIN_SPEED * dt / dist);
    if share >= 1.0 {
        return (to, true);
    }
    let mut c = from;
    for i in 0..3 {
        c[i] += (to[i] - from[i]) * share;
    }
    (c, false)
}

fn to_u8(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

#[derive(Default)]
struct Inner {
    /// What the lights show now (None = unknown, e.g. rainbow or a fresh bridge).
    shown: Option<[f32; 3]>,
    fade: Option<Fade>,
    /// Target the lights are gliding toward (temperature mode).
    glide: Option<[f32; 3]>,
    brightness: u8,
    last_sent: Option<[u8; 3]>,
    thread: bool,
    /// Breathing: (bright, dim) ends; each finished fade turns round toward the other one.
    breath: Option<([f32; 3], [f32; 3])>,
}

#[derive(Clone)]
pub struct Lighting {
    bridge: Bridge,
    inner: Arc<Mutex<Inner>>,
}

impl Lighting {
    pub fn new(bridge: Bridge) -> Self {
        Self { bridge, inner: Arc::new(Mutex::new(Inner::default())) }
    }

    /// Sends a fixed state now and cancels any fade. `color` is what it shows (None for rainbow).
    pub fn send_now(&self, cmd: &str, color: Option<[u8; 3]>) -> Result<(), String> {
        let mut g = self.inner.lock().unwrap();
        g.fade = None;
        g.glide = None;
        g.breath = None;
        let res = self.bridge.command(cmd);
        g.shown = if res.is_ok() { color.map(|c| c.map(f32::from)) } else { None };
        g.last_sent = None;
        res
    }

    /// Has the bridge take the lights back in case another program changed them. The colour
    /// itself is the bridge's last one, so this never disturbs a fade.
    pub fn hold(&self) -> Result<(), String> {
        let _g = self.inner.lock().unwrap();
        self.bridge.command("rgbhold")
    }

    /// Glides to `rgb` at `brightness`. A new target mid-glide is chased from where the lights are.
    pub fn fade_to(&self, rgb: [u8; 3], brightness: u8) {
        let to = rgb.map(f32::from);
        let mut g = self.inner.lock().unwrap();
        g.breath = None;
        g.fade = None;
        let target_now = g.glide.or(g.shown);
        if target_now == Some(to) && g.brightness == brightness {
            return;
        }
        if g.shown.is_none() {
            // Nothing known to glide from: show the colour straight away.
            let cmd = format!("rgb {} {} {} {brightness} 0", rgb[0], rgb[1], rgb[2]);
            if self.bridge.command(&cmd).is_ok() {
                g.shown = Some(to);
                g.brightness = brightness;
                g.last_sent = Some(rgb);
            }
            return;
        }
        if g.brightness != brightness {
            g.last_sent = None; // the first step is always sent
        }
        g.brightness = brightness;
        g.glide = Some(to);
        self.ensure_thread(&mut g);
    }

    /// Breathes `rgb` in and out at `brightness` until another command replaces it.
    pub fn breathe(&self, rgb: [u8; 3], brightness: u8) {
        let hi = rgb.map(f32::from);
        let lo = hi.map(|v| (v * BREATH_LOW).round());
        let mut g = self.inner.lock().unwrap();
        if g.breath == Some((hi, lo)) && g.brightness == brightness {
            return;
        }
        g.breath = Some((hi, lo));
        g.glide = None;
        g.brightness = brightness;
        g.last_sent = None;
        // Unknown starting point: start dim and breathe in.
        let from = g.shown.unwrap_or(lo);
        g.fade = Some(Fade { from, to: hi, started: Instant::now(), ms: BREATH_MS });
        self.ensure_thread(&mut g);
    }

    fn ensure_thread(&self, g: &mut Inner) {
        if !g.thread {
            g.thread = true;
            let me = self.clone();
            std::thread::spawn(move || me.run());
        }
    }

    /// Forgets what the lights show (bridge reconnected): the next target is sent directly.
    pub fn reset(&self) {
        let mut g = self.inner.lock().unwrap();
        g.fade = None;
        g.glide = None;
        g.breath = None;
        g.shown = None;
        g.last_sent = None;
    }

    fn run(self) {
        let mut last = Instant::now();
        loop {
            std::thread::sleep(STEP);
            let dt = last.elapsed().as_secs_f32().min(0.25);
            last = Instant::now();
            let mut g = self.inner.lock().unwrap();
            let (c, done) = match (g.fade, g.glide, g.shown) {
                (Some(fade), _, _) => fade.at(fade.started.elapsed()),
                (None, Some(to), Some(from)) => chase(from, to, dt),
                _ => {
                    g.glide = None;
                    g.thread = false;
                    return;
                }
            };
            let rgb = to_u8(c);
            if g.last_sent != Some(rgb) {
                let cmd = format!("rgb {} {} {} {} 0", rgb[0], rgb[1], rgb[2], g.brightness);
                if self.bridge.command(&cmd).is_err() {
                    // Bridge gone: drop everything; the next tick starts over from a known state.
                    g.fade = None;
                    g.glide = None;
                    g.breath = None;
                    g.shown = None;
                    g.last_sent = None;
                    g.thread = false;
                    return;
                }
                g.last_sent = Some(rgb);
            }
            g.shown = Some(c);
            if done {
                if let Some(fade) = g.fade {
                    g.fade = match g.breath {
                        // Turn round: breathe out after breathing in, and back.
                        Some((hi, lo)) => Some(Fade { from: c, to: if fade.to == hi { lo } else { hi }, started: Instant::now(), ms: BREATH_MS }),
                        None => None,
                    };
                } else {
                    g.glide = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_eases_from_start_to_target() {
        const FADE_MS: u64 = 2000;
        let f = Fade { from: [0.0, 255.0, 0.0], to: [255.0, 0.0, 0.0], started: Instant::now(), ms: FADE_MS };
        let ms = |m: u64| Duration::from_millis(m);
        assert_eq!(f.at(ms(0)), ([0.0, 255.0, 0.0], false));
        let (mid, done) = f.at(ms(FADE_MS / 2));
        assert!(!done && (mid[0] - 127.5).abs() < 0.01 && (mid[1] - 127.5).abs() < 0.01);
        // Slow start: after 10 % of the time the colour has moved well under 10 %.
        let (early, _) = f.at(ms(FADE_MS / 10));
        assert!(early[0] < 0.05 * 255.0, "{early:?}");
        assert_eq!(f.at(ms(FADE_MS)), ([255.0, 0.0, 0.0], true));
        assert_eq!(f.at(ms(FADE_MS * 3)), ([255.0, 0.0, 0.0], true));
    }

    #[test]
    fn chase_follows_smoothly_and_arrives() {
        let (from, to) = ([0.0, 255.0, 0.0], [255.0, 0.0, 0.0]);
        let mut c = from;
        let mut steps = Vec::new();
        for _ in 0..200 {
            let (n, done) = chase(c, to, 0.05);
            steps.push((n[0] - c[0]).abs());
            // Straight line: red gained equals green lost.
            assert!((n[0] + n[1] - 255.0).abs() < 0.01, "{n:?}");
            c = n;
            if done {
                break;
            }
        }
        assert_eq!(c, to);
        let secs = steps.len() as f32 * 0.05;
        assert!(secs > 1.0 && secs * 1000.0 <= GLIDE_SETTLE_MS as f32, "{secs}s");
        // No jump: the first step is a small share of the way, never the whole range.
        assert!(steps[0] < 20.0, "{steps:?}");
        // A target that moves a little each second keeps the colour moving, never jumping.
        let (n, _) = chase([100.0, 100.0, 100.0], [104.0, 100.0, 100.0], 0.05);
        assert!(n[0] > 100.0 && n[0] < 104.0);
    }
}
