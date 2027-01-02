//! Play history: every game session is measured in the background and saved when the game
//! closes (play time, FPS, temperatures, throttling), one JSON file per session.

use crate::playfps::{Bound, PlayFps};
use crate::telemetry::TelemetrySample;
use crate::util::{load_json, safe_name, save_json};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Shorter sessions are launcher hiccups and quick looks; not kept.
const MIN_PLAYED_MS: u64 = 120_000;
/// Sessions with less FPS data than this are not used as a yardstick.
const MIN_COMPARE_S: u32 = 600;
/// How many earlier sessions of the game "usual" is made of.
const COMPARE_WITH: usize = 5;
const KEEP: usize = 300;
/// A game out of sight this long is over: at once when nothing runs, later when the player
/// only switched to another running game.
const CLOSED_MS: u64 = 10_000;
const SWITCHED_MS: u64 = 300_000;
/// After an app restart, time for the running game to be found again.
const RESUME_MS: u64 = 30_000;
const CHECKPOINT_MS: u64 = 60_000;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Acc {
    sum: f64,
    n: u32,
    max: f32,
}

impl Acc {
    fn add(&mut self, v: Option<f32>) {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            self.max = if self.n == 0 { v } else { self.max.max(v) };
            self.sum += v as f64;
            self.n += 1;
        }
    }
    fn avg(&self) -> Option<f32> {
        (self.n > 0).then(|| (self.sum / self.n as f64) as f32)
    }
    fn max(&self) -> Option<f32> {
        (self.n > 0).then_some(self.max)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionFps {
    pub avg: f32,
    pub low1: f32,
}

/// Seconds the CPU was held back, by reason.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Limited {
    pub thermal: u32,
    pub power: u32,
    pub current: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub game_id: String,
    pub game: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub played_s: u32,
    /// Of the time actually played.
    pub fps: Option<SessionFps>,
    /// Seconds of menus and loading screens left out of `fps`; None in sessions from before
    /// they were told apart.
    #[serde(default)]
    pub skipped_s: Option<u32>,
    /// What limited the frame rate; None when it could not be told, and in older sessions.
    #[serde(default)]
    pub bound: Option<Bound>,
    pub avg_cpu: Option<f32>,
    pub avg_gpu: Option<f32>,
    pub avg_cpu_temp_c: Option<f32>,
    pub max_cpu_temp_c: Option<f32>,
    pub avg_gpu_temp_c: Option<f32>,
    pub max_gpu_temp_c: Option<f32>,
    pub avg_cpu_power_w: Option<f32>,
    pub avg_gpu_power_w: Option<f32>,
    /// None when the CPU limits could not be read (no bridge).
    pub limited: Option<Limited>,
}

/// One minute of the session.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub fps: Option<f32>,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    /// Load in %; missing in sessions from before it was kept.
    #[serde(default)]
    pub cpu: Option<f32>,
    #[serde(default)]
    pub gpu: Option<f32>,
    #[serde(default)]
    pub ram: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(flatten)]
    pub summary: Summary,
    pub series: Vec<Point>,
}

/// A session as listed, compared with the game's earlier ones.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    #[serde(flatten)]
    pub summary: Summary,
    /// Average FPS minus the average of the previous sessions; None without enough of them.
    pub fps_delta: Option<f32>,
    pub usual_fps: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Minute {
    ms: u64,
    fps: Acc,
    cpu_temp: Acc,
    gpu_temp: Acc,
    #[serde(default)]
    cpu: Acc,
    #[serde(default)]
    gpu: Acc,
    #[serde(default)]
    ram: Acc,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Recorder {
    game_id: String,
    game: String,
    started_at: u64,
    last_at: u64,
    played_ms: u64,
    #[serde(default)]
    play: PlayFps,
    cpu: Acc,
    gpu: Acc,
    cpu_temp: Acc,
    gpu_temp: Acc,
    cpu_power: Acc,
    gpu_power: Acc,
    limits_seen: bool,
    limited: Limited,
    minute: Minute,
    series: Vec<Point>,
}

impl Recorder {
    fn new(id: &str, game: &str, now: u64) -> Self {
        Self { game_id: id.into(), game: game.into(), started_at: now, last_at: now, ..Default::default() }
    }

    /// `frames` are the game's own frame times since the last tick, and only while it is in
    /// front: many games cap themselves in the background.
    fn feed(&mut self, s: &TelemetrySample, frames: &[f32], now: u64) {
        // Sleep and app restarts leave gaps; they are not play time.
        let dt = now.saturating_sub(self.last_at).min(5000);
        self.last_at = now;
        self.played_ms += dt;
        let (mut n, mut ms) = (0u32, 0f32);
        let valid = || frames.iter().copied().filter(|f| *f > 0.05 && *f < 5000.0);
        for f in valid() {
            n += 1;
            ms += f;
        }

        let g = s.gpu.as_ref();
        self.play.feed(g.and_then(|g| g.usage), valid());
        let gpu_temp = g.and_then(|g| g.temp_c);
        self.cpu.add(Some(s.cpu.usage));
        self.gpu.add(g.and_then(|g| g.usage));
        self.cpu_temp.add(s.cpu.temp_c);
        self.gpu_temp.add(gpu_temp);
        self.cpu_power.add(s.cpu.power_w);
        self.gpu_power.add(g.and_then(|g| g.power_w));
        if let Some(l) = &s.limits {
            self.limits_seen = true;
            match l.reason {
                Some("thermal") => self.limited.thermal += 1,
                Some("power") => self.limited.power += 1,
                Some("current") => self.limited.current += 1,
                _ => {}
            }
        }

        self.minute.ms += dt;
        self.minute.fps.add((ms > 0.0).then(|| n as f32 * 1000.0 / ms));
        self.minute.cpu_temp.add(s.cpu.temp_c);
        self.minute.gpu_temp.add(gpu_temp);
        self.minute.cpu.add(Some(s.cpu.usage));
        self.minute.gpu.add(g.and_then(|g| g.usage));
        self.minute.ram.add((s.mem.total_mb > 0.0).then(|| s.mem.used_mb / s.mem.total_mb * 100.0));
        if self.minute.ms >= 60_000 {
            self.close_minute();
        }
    }

    fn close_minute(&mut self) {
        let m = std::mem::take(&mut self.minute);
        self.series.push(Point {
            fps: m.fps.avg(),
            cpu_temp_c: m.cpu_temp.avg(),
            gpu_temp_c: m.gpu_temp.avg(),
            cpu: m.cpu.avg(),
            gpu: m.gpu.avg(),
            ram: m.ram.avg(),
        });
    }

    fn finish(mut self) -> Option<Session> {
        if self.played_ms < MIN_PLAYED_MS {
            return None;
        }
        if self.minute.ms >= 20_000 {
            self.close_minute();
        }
        let fps = self.play.finish();
        let summary = Summary {
            id: format!("gs-{}-{}", self.started_at, safe_name(&self.game_id).to_lowercase()),
            fps: fps.map(|f| SessionFps { avg: f.avg, low1: f.low1 }),
            skipped_s: fps.map(|f| f.skipped_s),
            bound: fps.and_then(|f| f.bound),
            game_id: self.game_id,
            game: self.game,
            started_at: self.started_at,
            ended_at: self.last_at,
            played_s: (self.played_ms / 1000) as u32,
            avg_cpu: self.cpu.avg(),
            avg_gpu: self.gpu.avg(),
            avg_cpu_temp_c: self.cpu_temp.avg(),
            max_cpu_temp_c: self.cpu_temp.max(),
            avg_gpu_temp_c: self.gpu_temp.avg(),
            max_gpu_temp_c: self.gpu_temp.max(),
            avg_cpu_power_w: self.cpu_power.avg(),
            avg_gpu_power_w: self.gpu_power.avg(),
            limited: self.limits_seen.then_some(self.limited),
        };
        Some(Session { summary, series: self.series })
    }
}

/// Follows the running game; owned by the telemetry thread.
pub struct Tracker {
    data_dir: PathBuf,
    open: Vec<Recorder>,
    started: u64,
    saved_at: u64,
}

impl Tracker {
    /// Picks up sessions that were open when the app last stopped.
    pub fn new(data_dir: &Path, now: u64) -> Self {
        Self { open: load_json(&open_path(data_dir)).unwrap_or_default(), data_dir: data_dir.into(), started: now, saved_at: now }
    }

    /// Call once per telemetry sample. Returns the sessions that just ended, already saved.
    pub fn tick(&mut self, game: Option<(&str, &str)>, s: &TelemetrySample, frames: &[f32], now: u64) -> Vec<Summary> {
        if let Some((id, name)) = game {
            // A session from long ago is a different one.
            let i = self.open.iter().position(|r| r.game_id == id && now.saturating_sub(r.last_at) <= SWITCHED_MS);
            match i {
                Some(i) => self.open[i].feed(s, frames, now),
                None => {
                    let mut r = Recorder::new(id, name, now);
                    r.feed(s, frames, now);
                    self.open.push(r);
                }
            }
        }
        let mut done = Vec::new();
        if now.saturating_sub(self.started) >= RESUME_MS {
            let wait = if game.is_some() { SWITCHED_MS } else { CLOSED_MS };
            let (over, open) = std::mem::take(&mut self.open).into_iter().partition(|r: &Recorder| now.saturating_sub(r.last_at) > wait);
            self.open = open;
            for r in over {
                let Some(session) = r.finish() else { continue };
                match save(&self.data_dir, &session) {
                    Ok(()) => done.push(session.summary),
                    Err(e) => crate::errlog::error(format!("oyun özeti kaydedilemedi: {e}")),
                }
            }
            if self.open.is_empty() {
                let _ = fs::remove_file(open_path(&self.data_dir)).ok();
            }
        }
        if !self.open.is_empty() && now.saturating_sub(self.saved_at) >= CHECKPOINT_MS {
            self.saved_at = now;
            if let Err(e) = save_json(&open_path(&self.data_dir), &self.open) {
                crate::errlog::error(format!("oyun oturumu ara kaydı: {e}"));
            }
        }
        done
    }
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("sessions")
}

fn open_path(data_dir: &Path) -> PathBuf {
    data_dir.join("session-open.json")
}

fn save(data_dir: &Path, s: &Session) -> Result<(), String> {
    save_json(&dir(data_dir).join(format!("{}.json", s.summary.id)), s)?;
    for old in summaries(data_dir).into_iter().skip(KEEP) {
        let _ = delete(data_dir, &old.id);
    }
    Ok(())
}

/// Newest first.
fn summaries(data_dir: &Path) -> Vec<Summary> {
    let mut out: Vec<Summary> = fs::read_dir(dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| load_json::<Session>(&e.path()).map(|s| s.summary))
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.started_at));
    out
}

/// Average FPS of the few sessions of the same game before `list[i]` (newest first).
fn usual_fps(list: &[Summary], i: usize) -> Option<f32> {
    if list[i].played_s < MIN_COMPARE_S {
        return None;
    }
    let before: Vec<f32> = list[i + 1..]
        .iter()
        // Sessions measured with menus and loading screens in them are not comparable.
        .filter(|s| s.game_id == list[i].game_id && s.played_s >= MIN_COMPARE_S && s.skipped_s.is_some() == list[i].skipped_s.is_some())
        .filter_map(|s| s.fps.map(|f| f.avg))
        .take(COMPARE_WITH)
        .collect();
    (before.len() >= 2).then(|| before.iter().sum::<f32>() / before.len() as f32)
}

fn compare(list: Vec<Summary>) -> Vec<Listed> {
    let usual: Vec<_> = (0..list.len()).map(|i| usual_fps(&list, i)).collect();
    list.into_iter()
        .zip(usual)
        .map(|(summary, usual_fps)| Listed { fps_delta: usual_fps.and_then(|u| summary.fps.map(|f| f.avg - u)), usual_fps, summary })
        .collect()
}

pub fn list(data_dir: &Path) -> Vec<Listed> {
    compare(summaries(data_dir))
}

/// Every saved session in full, newest first.
pub fn all(data_dir: &Path) -> Vec<Session> {
    summaries(data_dir).iter().filter_map(|s| get(data_dir, &s.id).ok()).collect()
}

pub fn get(data_dir: &Path, id: &str) -> Result<Session, String> {
    load_json(&dir(data_dir).join(format!("{}.json", safe_name(id)))).ok_or_else(|| "Oyun oturumu bulunamadı".into())
}

pub fn delete(data_dir: &Path, id: &str) -> Result<(), String> {
    fs::remove_file(dir(data_dir).join(format!("{}.json", safe_name(id)))).map_err(|e| e.to_string())
}

pub const TITLE: &str = "PC Monitor — oyun özeti";

/// Share of the session the processor must have been too hot for to be named as the reason.
const HOT_SHARE: f32 = 0.1;

/// One sentence on what limited the frame rate.
fn reason(bound: Option<Bound>, limited: Option<Limited>, played_s: u32, en: bool) -> Option<String> {
    let hot = limited.is_some_and(|l| l.thermal as f32 >= played_s as f32 * HOT_SHARE);
    let text = match (bound?, hot, en) {
        (Bound::Gpu, _, true) => "The graphics card ran at full load and the CPU kept up.",
        (Bound::Gpu, _, false) => "Ekran kartı tam yükte çalıştı, işlemci yetişti.",
        (Bound::Cpu, true, true) => "The CPU got hot, slowed down and limited the FPS.",
        (Bound::Cpu, true, false) => "İşlemci ısınıp yavaşladı ve FPS'i sınırladı.",
        (Bound::Cpu, false, true) => "The CPU or the game itself limited the FPS; the graphics card had room left.",
        (Bound::Cpu, false, false) => "FPS'i işlemci ya da oyunun kendisi sınırladı; ekran kartında pay vardı.",
        (Bound::Cap { fps }, _, true) => return Some(format!("FPS stayed at a limit of {fps} (V-Sync or a setting).")),
        (Bound::Cap { fps }, _, false) => return Some(format!("FPS {fps} sınırında kaldı (V-Sync ya da bir ayar).")),
        (Bound::Mixed, ..) => return None,
    };
    Some(text.into())
}

/// Text of the notification sent when a game closes.
pub fn body(l: &Listed) -> String {
    let en = crate::i18n::en();
    let s = &l.summary;
    let (h, m) = (s.played_s / 3600, s.played_s % 3600 / 60);
    let time = match (h, en) {
        (0, true) => format!("{m} min"),
        (0, false) => format!("{m} dk"),
        (_, true) => format!("{h} h {m} min"),
        (_, false) => format!("{h} sa {m} dk"),
    };
    let mut parts = vec![format!("{}: {time}", s.game)];
    if let Some(f) = s.fps {
        parts.push(if en { format!("{:.0} FPS average, 1% low {:.0}", f.avg, f.low1) } else { format!("ortalama {:.0} FPS, %1 low {:.0}", f.avg, f.low1) });
    }
    let temps: Vec<String> = [("CPU", s.max_cpu_temp_c), ("GPU", s.max_gpu_temp_c)].iter().filter_map(|(n, t)| t.map(|t| format!("{n} {t:.0}°C"))).collect();
    if !temps.is_empty() {
        parts.push(format!("{} {}", if en { "peak" } else { "en yüksek" }, temps.join(", ")));
    }
    let mut out = parts.join(" · ");
    if let Some(why) = reason(s.bound, s.limited, s.played_s, en) {
        out.push('\n');
        out.push_str(&why);
    }
    if let (Some(d), Some(u)) = (l.fps_delta, l.usual_fps) {
        // Smaller differences are the map and the menu, not the computer.
        if d.abs() >= 5.0 && d.abs() >= u * 0.1 {
            out.push_str(&match (d < 0.0, en) {
                (true, true) => format!("\n{:.0} FPS lower than your last sessions.", -d),
                (false, true) => format!("\n{d:.0} FPS higher than your last sessions."),
                (true, false) => format!("\nÖnceki oturumlardan {:.0} FPS düşük.", -d),
                (false, false) => format!("\nÖnceki oturumlardan {d:.0} FPS yüksek."),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::{CpuSample, LimitSample, MemSample};

    fn sample(temp: f32, reason: Option<&'static str>) -> TelemetrySample {
        TelemetrySample {
            t: 0,
            cpu: CpuSample { usage: 30.0, per_core: vec![], freq_mhz: 0.0, temp_c: Some(temp), power_w: Some(80.0) },
            mem: MemSample { used_mb: 8.0, total_mb: 32.0 },
            gpu: None,
            fps: None,
            fans: vec![],
            procs: vec![],
            game: None,
            limits: Some(LimitSample { power_limit_w: None, reason }),
        }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pcm-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_session_is_measured_and_saved_when_the_game_closes() {
        let dir = temp("sessions");
        let t0 = 1_800_000_000_000u64;
        let mut tr = Tracker::new(&dir, t0);
        // 99 frames of 10 ms and one of 100 ms each second: about 92 FPS, 1% low 10.
        let mut frames = vec![10.0f32; 99];
        frames.push(100.0);
        let g = Some(("g:1", "Game"));
        for i in 0..200u64 {
            let s = sample(if i == 50 { 91.0 } else { 70.0 }, (i < 40).then_some("power"));
            assert!(tr.tick(g, &s, &frames, t0 + i * 1000).is_empty());
        }
        // The app restarts in the middle and picks the session up again.
        assert!(open_path(&dir).exists());
        let t1 = t0 + 200_000;
        tr.saved_at = 0;
        tr.tick(g, &sample(70.0, None), &frames, t1);
        let mut tr = Tracker::new(&dir, t1 + 20_000);
        assert!(tr.tick(None, &sample(70.0, None), &[], t1 + 21_000).is_empty(), "waits for the game to be found");
        for i in 0..60u64 {
            tr.tick(g, &sample(70.0, None), &frames, t1 + 25_000 + i * 1000);
        }
        let end = t1 + 25_000 + 60_000;
        assert!(tr.tick(None, &sample(50.0, None), &[], end + 1000).is_empty());
        let done = tr.tick(None, &sample(50.0, None), &[], end + 15_000);
        assert_eq!(done.len(), 1);
        let s = &done[0];
        assert!((255..=275).contains(&s.played_s), "{}", s.played_s);
        let fps = s.fps.unwrap();
        assert!((fps.avg - 91.7).abs() < 0.5 && (fps.low1 - 10.0).abs() < 0.1, "{fps:?}");
        assert_eq!(s.max_cpu_temp_c, Some(91.0));
        assert_eq!(s.limited, Some(Limited { power: 40, ..Default::default() }));
        assert!(!open_path(&dir).exists());
        let full = get(&dir, &s.id).unwrap();
        assert_eq!(full.series.len(), 5, "four minutes and a 24 s tail");
        assert_eq!((full.series[0].cpu, full.series[0].gpu, full.series[0].ram), (Some(30.0), None, Some(25.0)));
        // A session from before the load was kept still opens.
        let old = r#"{"fps":60.0,"cpuTempC":70.0,"gpuTempC":null}"#;
        assert_eq!(serde_json::from_str::<Point>(old).unwrap().cpu, None);
        assert_eq!(list(&dir).len(), 1);
        delete(&dir, &s.id).unwrap();
        assert!(list(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn switching_between_games_keeps_both_and_short_ones_are_dropped() {
        let dir = temp("sessions-switch");
        let t0 = 1_800_000_000_000u64;
        let mut tr = Tracker::new(&dir, t0);
        let s = sample(60.0, None);
        let mut now = t0;
        for i in 0..400u64 {
            now += 1000;
            let g = if i / 100 % 2 == 0 { ("a", "A") } else { ("b", "B") };
            assert!(tr.tick(Some(g), &s, &[], now).is_empty());
        }
        assert_eq!(tr.open.len(), 2);
        let done = tr.tick(None, &s, &[], now + 200_000);
        assert_eq!(done.len(), 2);
        assert!(done.iter().all(|d| d.played_s > 190 && d.fps.is_none()));
        // One minute is not a session.
        for i in 0..60u64 {
            tr.tick(Some(("c", "C")), &s, &[], now + 300_000 + i * 1000);
        }
        assert!(tr.tick(None, &s, &[], now + 400_000).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compared_with_earlier_sessions_of_the_same_game() {
        let mk = |game: &str, at: u64, fps: f32, played_s: u32| Summary {
            id: at.to_string(),
            game_id: game.into(),
            game: game.into(),
            started_at: at,
            ended_at: at,
            played_s,
            fps: Some(SessionFps { avg: fps, low1: fps / 2.0 }),
            skipped_s: Some(0),
            bound: None,
            avg_cpu: None,
            avg_gpu: None,
            avg_cpu_temp_c: None,
            max_cpu_temp_c: Some(80.0),
            avg_gpu_temp_c: None,
            max_gpu_temp_c: None,
            avg_cpu_power_w: None,
            avg_gpu_power_w: None,
            limited: None,
        };
        let l = compare(vec![mk("a", 5, 100.0, 5040), mk("b", 4, 10.0, 900), mk("a", 3, 118.0, 900), mk("a", 2, 20.0, 60), mk("a", 1, 122.0, 900)]);
        assert_eq!(l[0].usual_fps, Some(120.0), "other games and short sessions do not count");
        assert_eq!(l[0].fps_delta, Some(-20.0));
        assert_eq!(l[2].fps_delta, None, "one earlier session is not a habit");
        let old = |at, fps| Summary { skipped_s: None, ..mk("a", at, fps, 900) };
        let mixed = compare(vec![mk("a", 5, 100.0, 900), old(3, 60.0), old(2, 60.0)]);
        assert_eq!(mixed[0].usual_fps, None, "measured differently");
        let b = body(&l[0]);
        assert!(b.contains("20 FPS") && b.contains('\n'), "{b}");
    }

    #[test]
    fn says_in_words_what_held_the_game_back() {
        let hot = Some(Limited { thermal: 200, ..Default::default() });
        let cool = Some(Limited { thermal: 20, power: 900, ..Default::default() });
        assert_eq!(reason(Some(Bound::Gpu), cool, 1000, false), Some("Ekran kartı tam yükte çalıştı, işlemci yetişti.".into()));
        assert_eq!(reason(Some(Bound::Cpu), cool, 1000, false), Some("FPS'i işlemci ya da oyunun kendisi sınırladı; ekran kartında pay vardı.".into()));
        assert_eq!(reason(Some(Bound::Cpu), hot, 1000, false), Some("İşlemci ısınıp yavaşladı ve FPS'i sınırladı.".into()));
        assert_eq!(reason(Some(Bound::Cap { fps: 60 }), hot, 1000, true), Some("FPS stayed at a limit of 60 (V-Sync or a setting).".into()));
        assert_eq!(reason(Some(Bound::Mixed), None, 1000, false), None);
        assert_eq!(reason(None, None, 1000, false), None);
    }

    #[test]
    fn sessions_from_before_have_no_reason() {
        let old = r#"{"id":"x","gameId":"g","game":"G","startedAt":1,"endedAt":2,"playedS":900,"fps":null,"series":[]}"#;
        assert_eq!(serde_json::from_str::<Session>(old).unwrap().summary.bound, None);
        assert_eq!(serde_json::to_string(&Bound::Cap { fps: 60 }).unwrap(), r#"{"by":"cap","fps":60}"#);
    }
}
