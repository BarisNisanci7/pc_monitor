//! The one way lighting commands reach the bridge. Fixed colours go out at once; the
//! temperature mode glides: a small thread moves the colour toward its target many times a
//! second, speeding up and slowing down gently, so a target that moves a little every second
//! is followed in one steady motion. Holding the lock while sending keeps a fixed colour from
//! being overwritten by a fade step that was already on its way.

use crate::bridge::Bridge;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a glide across the whole colour range takes to settle (tests wait this long).
#[cfg_attr(not(test), allow(dead_code))]
pub const GLIDE_SETTLE_MS: u64 = 4500;
/// One breath in or out at the normal speed (a full breath is twice this).
pub const BREATH_MS: u64 = 2500;
/// How far a breath dims: the colour drops to this share of itself.
pub const BREATH_LOW: f32 = 0.06;
const STEP: Duration = Duration::from_millis(50);
/// Step on a controller with its own connection, as far as the controller keeps up.
const FAST_STEP: Duration = Duration::from_millis(25);
/// Least pause between two steps, so other lighting commands get their turn.
const MIN_PAUSE: Duration = Duration::from_millis(5);

/// Effect speeds the user can pick: 1 (slow) to 5 (fast).
pub const SPEED_NORMAL: u8 = 3;
pub const SPEED_MAX: u8 = 5;

/// What an effect speed means for the modes the app moves itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// One breath in or out.
    pub breath_ms: u64,
    /// How eagerly a glide follows its target, per second: it trails a moving one by 2 / this.
    pub glide_rate: f32,
    /// Share of the way the temperature behind the colour moves toward each new reading.
    pub temp_alpha: f32,
}

pub fn pace(speed: u8) -> Pace {
    let (breath_ms, glide_rate, temp_alpha) = match speed {
        0 | 1 => (5000, 1.0, 0.15),
        2 => (3500, 1.4, 0.2),
        SPEED_NORMAL => (BREATH_MS, 2.0, 0.3),
        4 => (1600, 3.0, 0.5),
        _ => (1000, 4.5, 0.8),
    };
    Pace { breath_ms, glide_rate, temp_alpha }
}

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

    /// The same fade, as far along as it is now, taking `ms` in all from here on.
    pub fn at_pace(self, ms: u64) -> Self {
        let x = (self.started.elapsed().as_secs_f32() / (self.ms.max(1) as f32 / 1000.0)).clamp(0.0, 1.0);
        let now = Instant::now();
        Fade { started: now.checked_sub(Duration::from_millis(ms).mul_f32(x)).unwrap_or(now), ms, ..self }
    }
}

/// One glide step of `dt` seconds from `from` toward `to` at `rate`, and whether it has arrived (pure;
/// unit-tested). A critically damped spring: `speed` carries over from step to step, so a new
/// target bends the motion instead of restarting it, and it does not swing past the target.
pub fn chase(from: [f32; 3], speed: &mut [f32; 3], to: [f32; 3], rate: f32, dt: f32) -> ([f32; 3], bool) {
    let decay = (-rate * dt).exp();
    let mut c = to;
    let mut arrived = true;
    for i in 0..3 {
        let off = from[i] - to[i];
        let pull = speed[i] + rate * off;
        let left = (off + pull * dt) * decay;
        speed[i] = (speed[i] - rate * pull * dt) * decay;
        c[i] = to[i] + left;
        arrived &= left.abs() < 0.5 && speed[i].abs() < 1.0;
    }
    if arrived {
        *speed = [0.0; 3];
        return (to, true);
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
    /// How fast the glide is moving, per channel (units a second).
    speed: [f32; 3],
    /// How eagerly it glides, from the chosen effect speed.
    rate: f32,
    brightness: u8,
    last_sent: Option<[u8; 3]>,
    thread: bool,
    /// Breathing: (bright, dim) ends; each finished fade turns round toward the other one.
    breath: Option<([f32; 3], [f32; 3])>,
    /// Length of one breath in or out.
    breath_ms: u64,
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
        let res = self.bridge.light(cmd);
        g.shown = if res.is_ok() { color.map(|c| c.map(f32::from)) } else { None };
        g.last_sent = None;
        res
    }

    /// Has the bridge take the lights back in case another program changed them. The colour
    /// itself is the bridge's last one, so this never disturbs a fade.
    pub fn hold(&self) -> Result<(), String> {
        let _g = self.inner.lock().unwrap();
        self.bridge.light("rgbhold")
    }

    /// Glides to `rgb` at `brightness`. A new target mid-glide is chased from where the lights are.
    pub fn fade_to(&self, rgb: [u8; 3], brightness: u8, speed: u8) {
        let to = rgb.map(f32::from);
        let mut g = self.inner.lock().unwrap();
        g.rate = pace(speed).glide_rate;
        g.breath = None;
        g.fade = None;
        let target_now = g.glide.or(g.shown);
        if target_now == Some(to) && g.brightness == brightness {
            return;
        }
        if g.shown.is_none() {
            // Nothing known to glide from: show the colour straight away.
            let cmd = format!("rgb {} {} {} {brightness} 0", rgb[0], rgb[1], rgb[2]);
            if self.bridge.light(&cmd).is_ok() {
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
        if g.glide.is_none() {
            g.speed = [0.0; 3];
        }
        g.glide = Some(to);
        self.ensure_thread(&mut g);
    }

    /// Breathes `rgb` in and out at `brightness` until another command replaces it. A new speed
    /// carries on from the point the breath has reached.
    pub fn breathe(&self, rgb: [u8; 3], brightness: u8, speed: u8) {
        let ms = pace(speed).breath_ms;
        let hi = rgb.map(f32::from);
        let lo = hi.map(|v| (v * BREATH_LOW).round());
        let mut g = self.inner.lock().unwrap();
        if g.breath == Some((hi, lo)) && g.brightness == brightness {
            if g.breath_ms != ms {
                g.breath_ms = ms;
                g.fade = g.fade.map(|f| f.at_pace(ms));
            }
            return;
        }
        g.breath = Some((hi, lo));
        g.breath_ms = ms;
        g.glide = None;
        g.brightness = brightness;
        g.last_sent = None;
        // Unknown starting point: start dim and breathe in.
        let from = g.shown.unwrap_or(lo);
        g.fade = Some(Fade { from, to: hi, started: Instant::now(), ms });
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
            // Without a line of its own the controller shares one with the sensors: go easy on it.
            let pause = if self.bridge.has_light_line() { FAST_STEP.saturating_sub(last.elapsed()).max(MIN_PAUSE) } else { STEP };
            std::thread::sleep(pause);
            let dt = last.elapsed().as_secs_f32().min(0.25);
            last = Instant::now();
            let mut g = self.inner.lock().unwrap();
            let (c, done) = match (g.fade, g.glide, g.shown) {
                (Some(fade), _, _) => fade.at(fade.started.elapsed()),
                (None, Some(to), Some(from)) => {
                    let mut speed = g.speed;
                    let step = chase(from, &mut speed, to, g.rate, dt);
                    g.speed = speed;
                    step
                }
                _ => {
                    g.glide = None;
                    g.thread = false;
                    return;
                }
            };
            let rgb = to_u8(c);
            if g.last_sent != Some(rgb) {
                let cmd = format!("rgb {} {} {} {} 0", rgb[0], rgb[1], rgb[2], g.brightness);
                if let Err(e) = self.bridge.light(&cmd) {
                    // Refused or bridge gone: drop everything; the next tick starts over.
                    if self.bridge.is_running() {
                        crate::errlog::error(format!("aydınlatma: {e}"));
                    }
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
                        Some((hi, lo)) => Some(Fade { from: c, to: if fade.to == hi { lo } else { hi }, started: Instant::now(), ms: g.breath_ms }),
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
    fn every_speed_step_is_faster_than_the_one_before() {
        assert_eq!(pace(SPEED_NORMAL), Pace { breath_ms: 2500, glide_rate: 2.0, temp_alpha: 0.3 }, "3 stays as it was");
        let settle = |speed: u8| {
            let (mut c, mut v) = ([0.0; 3], [0.0; 3]);
            (1..2000).find(|_| {
                let (n, done) = chase(c, &mut v, [255.0; 3], pace(speed).glide_rate, 0.025);
                c = n;
                done
            })
        };
        for s in 1..SPEED_MAX {
            let (a, b) = (pace(s), pace(s + 1));
            assert!(b.breath_ms < a.breath_ms && b.temp_alpha > a.temp_alpha && b.temp_alpha <= 1.0, "{a:?} {b:?}");
            assert!(settle(s + 1).unwrap() < settle(s).unwrap(), "{s}");
        }
    }

    #[test]
    fn a_new_speed_carries_on_from_the_same_colour() {
        let started = Instant::now() - Duration::from_millis(1000);
        let slow = Fade { from: [0.0; 3], to: [200.0; 3], started, ms: 5000 };
        let fast = slow.at_pace(1000);
        let (a, b) = (slow.at(started.elapsed()).0[0], fast.at(fast.started.elapsed()).0[0]);
        assert!((a - b).abs() < 3.0, "jumps from {a} to {b}");
        let left = Duration::from_millis(1000).saturating_sub(fast.started.elapsed());
        assert!(left > Duration::from_millis(700) && left <= Duration::from_millis(800), "{left:?}");
    }

    #[test]
    fn a_slowly_moving_target_is_followed_without_stopping() {
        // The temperature mode: the target moves a few units once a second.
        const DT: f32 = 0.025;
        let mut c = [0.0; 3];
        let mut to = [0.0; 3];
        let mut speed = [0.0; 3];
        let mut path = Vec::new();
        for i in 0..(14.0 / DT) as usize {
            if i % (1.0 / DT) as usize == 0 {
                to[0] += 4.0;
            }
            c = chase(c, &mut speed, to, pace(SPEED_NORMAL).glide_rate, DT).0;
            path.push(c[0]);
        }
        // Once it is under way, every tenth of a second moves it: on average 0.4 units.
        let moved: Vec<f32> = path[(6.0 / DT) as usize..].windows(5).map(|w| w[4] - w[0]).collect();
        let (least, most) = moved.iter().fold((f32::MAX, 0.0f32), |(l, m), v| (l.min(*v), m.max(*v)));
        assert!(least > 0.2 && most < 0.7, "moves between {least} and {most} units in 0.1 s");
    }

    #[test]
    fn chase_follows_smoothly_and_arrives() {
        let (from, to) = ([0.0, 255.0, 0.0], [255.0, 0.0, 0.0]);
        let mut c = from;
        let mut speed = [0.0; 3];
        let mut steps = Vec::new();
        let rate = pace(SPEED_NORMAL).glide_rate;
        for _ in 0..200 {
            let (n, done) = chase(c, &mut speed, to, rate, 0.05);
            steps.push((n[0] - c[0]).abs());
            // Straight line: red gained equals green lost.
            assert!((n[0] + n[1] - 255.0).abs() < 0.01 && n[0] <= 255.0, "{n:?}");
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
        // It eases in and never swings past the target.
        assert!(steps[0] < steps[5], "{steps:?}");
        // The size of the steps does not change where it is: two small ones equal a big one.
        let (mut one, mut two) = ([30.0, 0.0, 0.0], [30.0, 0.0, 0.0]);
        let big = chase(from, &mut one, to, rate, 0.2).0;
        let small = chase(chase(from, &mut two, to, rate, 0.1).0, &mut two, to, rate, 0.1).0;
        assert!((big[0] - small[0]).abs() < 0.01 && (one[0] - two[0]).abs() < 0.05, "{big:?} {small:?}");
    }
}
