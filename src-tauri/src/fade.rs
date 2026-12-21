//! The one way lighting commands reach the bridge. Fixed colours go out at once; the
//! temperature mode fades: a small thread walks the colour to its new target over
//! FADE_MS in ~20 steps a second, with an ease-in-out curve, so the lights glide instead
//! of jumping. Holding the lock while sending keeps a fixed colour from being
//! overwritten by a fade step that was already on its way.

use crate::bridge::Bridge;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const FADE_MS: u64 = 2000;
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

fn to_u8(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

#[derive(Default)]
struct Inner {
    /// What the lights show now (None = unknown, e.g. rainbow or a fresh bridge).
    shown: Option<[f32; 3]>,
    fade: Option<Fade>,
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
        g.breath = None;
        let res = self.bridge.command(cmd);
        g.shown = if res.is_ok() { color.map(|c| c.map(f32::from)) } else { None };
        g.last_sent = None;
        res
    }

    /// Glides to `rgb` at `brightness`. A new target mid-fade starts from where the lights are.
    pub fn fade_to(&self, rgb: [u8; 3], brightness: u8) {
        let to = rgb.map(f32::from);
        let mut g = self.inner.lock().unwrap();
        g.breath = None;
        let target_now = g.fade.map(|f| f.to).or(g.shown);
        if target_now == Some(to) && g.brightness == brightness {
            return;
        }
        let Some(from) = g.shown else {
            // Nothing known to fade from: show the colour straight away.
            let cmd = format!("rgb {} {} {} {brightness} 0", rgb[0], rgb[1], rgb[2]);
            if self.bridge.command(&cmd).is_ok() {
                g.shown = Some(to);
                g.brightness = brightness;
                g.last_sent = Some(rgb);
            }
            return;
        };
        g.brightness = brightness;
        g.last_sent = None; // brightness may have changed: the first step is always sent
        g.fade = Some(Fade { from, to, started: Instant::now(), ms: FADE_MS });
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
        g.breath = None;
        g.shown = None;
        g.last_sent = None;
    }

    fn run(self) {
        loop {
            std::thread::sleep(STEP);
            let mut g = self.inner.lock().unwrap();
            let Some(fade) = g.fade else {
                g.thread = false;
                return;
            };
            let (c, done) = fade.at(fade.started.elapsed());
            let rgb = to_u8(c);
            if g.last_sent != Some(rgb) {
                let cmd = format!("rgb {} {} {} {} 0", rgb[0], rgb[1], rgb[2], g.brightness);
                if self.bridge.command(&cmd).is_err() {
                    // Bridge gone: drop the fade; the next tick starts over from a known state.
                    g.fade = None;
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
                g.fade = match g.breath {
                    // Turn round: breathe out after breathing in, and back.
                    Some((hi, lo)) => Some(Fade { from: c, to: if fade.to == hi { lo } else { hi }, started: Instant::now(), ms: BREATH_MS }),
                    None => None,
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_eases_from_start_to_target() {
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
}
