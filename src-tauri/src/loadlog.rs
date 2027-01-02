//! Load history: what the processor, graphics card and memory did, every ten seconds, and the
//! programs behind it, every minute. One small text file per local day under
//! `<data>/load-history`, kept for KEEP_DAYS. Nothing leaves the computer.

use crate::sensorlog::{local_offset_ms, local_stamp};
use crate::state::ProcSnap;
use crate::telemetry::TelemetrySample;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const KEEP_DAYS: u64 = 30;
/// Seconds one row stands for.
pub const ROW_S: u64 = 10;
const PREFIX: &str = "load-";
const EXT: &str = ".tsv";
/// Programs written down per minute: the busiest, and the ones that hold the most memory.
const TOP_CPU: usize = 5;
const TOP_MEM: usize = 3;

/// The columns of a row, in file order.
pub const CPU: usize = 0;
pub const GPU: usize = 1;
pub const RAM: usize = 2;
pub const VRAM: usize = 3;
pub const CPU_TEMP: usize = 4;
pub const GPU_TEMP: usize = 5;
pub const CPU_POWER: usize = 6;
pub const GPU_POWER: usize = 7;
pub const FPS: usize = 8;
pub const COLUMNS: usize = 9;

pub type Values = [Option<f32>; COLUMNS];

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub name: String,
    pub cpu: f32,
    pub mem_mb: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// Unix seconds at the start of the ten seconds.
    Load(u64, Values),
    /// Unix seconds at the start of the minute, the game that ran, the programs on top.
    Minute(u64, String, Vec<Program>),
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("load-history")
}

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    pub avg: Option<f32>,
    pub max: Option<f32>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameSpan {
    pub name: String,
    pub from: u64,
    pub to: u64,
}

/// A stretch of the history in `series[column][bucket]`; a bucket without rows is empty.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub from: u64,
    pub to: u64,
    pub bucket_s: u64,
    pub series: Vec<Vec<Option<f32>>>,
    pub stats: Vec<Stat>,
    pub games: Vec<GameSpan>,
    /// Seconds that were recorded.
    pub recorded_s: u64,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgramUse {
    pub name: String,
    pub cpu_avg: f32,
    pub cpu_max: f32,
    pub mem_avg_mb: f32,
    pub mem_max_mb: f32,
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        match self {
            Line::Load(t, v) => {
                write!(f, "L\t{t}")?;
                for (i, v) in v.iter().enumerate() {
                    match v.filter(|v| v.is_finite()) {
                        // Percentages with one decimal; degrees, watts and frames are whole.
                        Some(v) if i <= VRAM => write!(f, "\t{}", (v * 10.0).round() / 10.0)?,
                        Some(v) => write!(f, "\t{}", v.round())?,
                        None => write!(f, "\t")?,
                    }
                }
                Ok(())
            }
            Line::Minute(t, game, programs) => {
                write!(f, "P\t{t}\t{}", clean(game))?;
                for p in programs {
                    write!(f, "\t{}\t{}\t{}", clean(&p.name), (p.cpu * 10.0).round() / 10.0, p.mem_mb.round())?;
                }
                Ok(())
            }
        }
    }
}

/// None for a line that was cut off, e.g. by a power cut.
fn parse(line: &str) -> Option<Line> {
    let mut f = line.split('\t');
    let (kind, t) = (f.next()?, f.next()?.parse().ok()?);
    let rest: Vec<&str> = f.collect();
    match kind {
        "L" if rest.len() == COLUMNS => {
            let mut v: Values = [None; COLUMNS];
            for (v, s) in v.iter_mut().zip(rest) {
                if !s.is_empty() {
                    *v = Some(s.parse().ok()?);
                }
            }
            Some(Line::Load(t, v))
        }
        "P" if rest.len() > 1 && rest.len() % 3 == 1 => {
            let programs = rest[1..]
                .chunks(3)
                .map(|p| Some(Program { name: p[0].into(), cpu: p[1].parse().ok()?, mem_mb: p[2].parse().ok()? }))
                .collect::<Option<Vec<_>>>()?;
            Some(Line::Minute(t, rest[0].into(), programs))
        }
        _ => None,
    }
}

fn day_of(t_s: u64, offset_ms: i64) -> String {
    local_stamp(t_s * 1000, offset_ms).0
}

/// The file is opened for every line, so that it can be deleted or copied at any time.
fn append(dir: &Path, line: &Line, offset_ms: i64) -> std::io::Result<()> {
    let (Line::Load(t, _) | Line::Minute(t, ..)) = line;
    fs::create_dir_all(dir)?;
    let mut f = fs::OpenOptions::new().create(true).append(true).open(dir.join(format!("{PREFIX}{}{EXT}", day_of(*t, offset_ms))))?;
    f.write_all(format!("{line}\n").as_bytes())
}

/// (day, path) of every recorded day.
fn days(dir: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let day = name.strip_prefix(PREFIX)?.strip_suffix(EXT)?;
            Some((day.to_string(), e.path()))
        })
        .collect()
}

/// Removes the days from before the last KEEP_DAYS.
fn prune(dir: &Path, now_s: u64, offset_ms: i64) {
    let first = day_of(now_s.saturating_sub(KEEP_DAYS * 86_400), offset_ms);
    for (day, path) in days(dir) {
        if day < first {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn clear(data_dir: &Path) -> Result<(), String> {
    for (_, path) in days(&dir(data_dir)) {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Every line in `from..to` (unix seconds), day by day.
pub fn read(data_dir: &Path, from: u64, to: u64, mut each: impl FnMut(Line)) {
    // A day wider on both sides: the clock may have been in another time zone.
    let (first, last) = (day_of(from.saturating_sub(86_400), 0), day_of(to + 86_400, 0));
    let mut files = days(&dir(data_dir));
    files.retain(|(d, _)| *d >= first && *d <= last);
    files.sort();
    for (_, path) in files {
        let Ok(bytes) = fs::read(path) else { continue };
        for line in String::from_utf8_lossy(&bytes).lines() {
            if let Some(l) = parse(line) {
                let (Line::Load(t, _) | Line::Minute(t, ..)) = &l;
                if (from..to).contains(t) {
                    each(l);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Mean {
    sum: f64,
    n: u32,
    max: f32,
}

impl Mean {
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
}

/// The history between two moments, averaged over buckets of `bucket_s` seconds.
pub fn history(data_dir: &Path, from: u64, to: u64, bucket_s: u64) -> History {
    let bucket_s = bucket_s.max(ROW_S);
    let n = to.saturating_sub(from).div_ceil(bucket_s).min(20_000) as usize;
    let mut buckets = vec![[Mean::default(); COLUMNS]; n];
    let mut all = [Mean::default(); COLUMNS];
    let mut games: Vec<GameSpan> = Vec::new();
    let mut rows = 0;
    read(data_dir, from, to, |l| match l {
        Line::Load(t, v) => {
            rows += 1;
            let Some(b) = buckets.get_mut(((t - from) / bucket_s) as usize) else { return };
            for i in 0..COLUMNS {
                b[i].add(v[i]);
                all[i].add(v[i]);
            }
        }
        Line::Minute(_, game, _) if game.is_empty() => {}
        Line::Minute(t, game, _) => match games.last_mut() {
            Some(g) if g.name == game && (g.from..=g.to).contains(&t) => g.to = t + 60,
            _ => games.push(GameSpan { name: game, from: t, to: t + 60 }),
        },
    });
    History {
        from,
        to,
        bucket_s,
        series: (0..COLUMNS).map(|i| buckets.iter().map(|b| b[i].avg()).collect()).collect(),
        stats: all.iter().map(|m| Stat { avg: m.avg(), max: m.avg().map(|_| m.max) }).collect(),
        games,
        recorded_s: rows * ROW_S,
    }
}

/// How many minutes were recorded between two moments, and the programs in them by the work
/// they did.
pub fn programs(data_dir: &Path, from: u64, to: u64) -> (u64, Vec<ProgramUse>) {
    let mut seen: HashMap<String, (Mean, Mean)> = HashMap::new();
    let mut minutes = 0u64;
    read(data_dir, from, to, |l| {
        let Line::Minute(_, _, programs) = l else { return };
        minutes += 1;
        for p in programs {
            let (cpu, mem) = seen.entry(p.name).or_default();
            cpu.add(Some(p.cpu));
            mem.add(Some(p.mem_mb));
        }
    });
    let mut out: Vec<ProgramUse> = seen
        .into_iter()
        .map(|(name, (cpu, mem))| ProgramUse {
            name,
            // A minute a program is not written down for, it did next to nothing in.
            cpu_avg: (cpu.sum / minutes.max(1) as f64) as f32,
            cpu_max: cpu.max,
            mem_avg_mb: mem.avg().unwrap_or(0.0),
            mem_max_mb: mem.max,
        })
        .collect();
    out.sort_by(|a, b| b.cpu_avg.total_cmp(&a.cpu_avg).then(b.mem_avg_mb.total_cmp(&a.mem_avg_mb)).then(a.name.cmp(&b.name)));
    (minutes, out)
}

/// Writes the history; owned by the telemetry thread and fed once per sample.
pub struct LoadLog {
    dir: PathBuf,
    offset_ms: i64,
    offset_at: u64,
    day: String,
    /// The ten seconds being measured, counted from 1970.
    row: u64,
    values: [Mean; COLUMNS],
    minute: u64,
    ticks: u32,
    programs: HashMap<String, (f32, f32)>,
    game: String,
}

impl LoadLog {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: dir(data_dir),
            offset_ms: 0,
            offset_at: 0,
            day: String::new(),
            row: 0,
            values: Default::default(),
            minute: 0,
            ticks: 0,
            programs: HashMap::new(),
            game: String::new(),
        }
    }

    pub fn feed(&mut self, s: &TelemetrySample, procs: &[ProcSnap]) -> std::io::Result<()> {
        let now = s.t / 1000;
        if self.offset_at == 0 || now.abs_diff(self.offset_at) > 600 {
            self.offset_ms = local_offset_ms();
            self.offset_at = now;
        }
        let mut done = Vec::new();
        if now / ROW_S != self.row {
            done.extend(self.close_row());
            self.row = now / ROW_S;
        }
        if now / 60 != self.minute {
            done.extend(self.close_minute());
            self.minute = now / 60;
        }

        let g = s.gpu.as_ref();
        let share = |used: Option<f32>, total: Option<f32>| used.zip(total).filter(|(_, t)| *t > 0.0).map(|(u, t)| u / t * 100.0);
        let now: Values = [
            Some(s.cpu.usage),
            g.and_then(|g| g.usage),
            share(Some(s.mem.used_mb), Some(s.mem.total_mb)),
            g.and_then(|g| share(g.mem_used_mb, g.mem_total_mb)),
            s.cpu.temp_c,
            g.and_then(|g| g.temp_c),
            s.cpu.power_w,
            g.and_then(|g| g.power_w),
            s.fps.as_ref().map(|f| f.fps),
        ];
        for (m, v) in self.values.iter_mut().zip(now) {
            m.add(v);
        }
        self.ticks += 1;
        // Pid 0 is the idle time of the processor, not a program.
        for p in procs.iter().filter(|p| p.pid != 0) {
            match self.programs.get_mut(p.name.as_str()) {
                Some((cpu, mem)) => {
                    *cpu += p.cpu;
                    *mem += p.mem_mb;
                }
                None => {
                    self.programs.insert(p.name.clone(), (p.cpu, p.mem_mb));
                }
            }
        }
        if let Some(g) = &s.game {
            self.game.clone_from(&g.name);
        }

        for line in done {
            self.write(&line)?;
        }
        Ok(())
    }

    /// Recording was switched off: what was being measured is dropped.
    pub fn stop(&mut self) {
        self.values = Default::default();
        self.programs.clear();
        self.ticks = 0;
        self.game.clear();
    }

    fn close_row(&mut self) -> Option<Line> {
        let v = std::mem::take(&mut self.values);
        v[CPU].avg()?;
        Some(Line::Load(self.row * ROW_S, v.map(|m| m.avg())))
    }

    fn close_minute(&mut self) -> Option<Line> {
        let ticks = std::mem::take(&mut self.ticks).max(1) as f32;
        let game = std::mem::take(&mut self.game);
        let mut all: Vec<Program> = self.programs.drain().map(|(name, (cpu, mem))| Program { name, cpu: cpu / ticks, mem_mb: mem / ticks }).collect();
        if all.is_empty() {
            return None;
        }
        all.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem_mb.total_cmp(&a.mem_mb)));
        let mut rest = all.split_off(all.iter().take(TOP_CPU).take_while(|p| p.cpu >= 0.05).count());
        rest.sort_by(|a, b| b.mem_mb.total_cmp(&a.mem_mb));
        rest.truncate(TOP_MEM);
        all.append(&mut rest);
        Some(Line::Minute(self.minute * 60, game, all))
    }

    fn write(&mut self, line: &Line) -> std::io::Result<()> {
        let (Line::Load(t, _) | Line::Minute(t, ..)) = line;
        let day = day_of(*t, self.offset_ms);
        if day != self.day {
            prune(&self.dir, *t, self.offset_ms);
            self.day = day;
        }
        append(&self.dir, line, self.offset_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::GpuSample;
    use crate::telemetry::{CpuSample, GameRef, MemSample};

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pcm-loadlog-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn sample(t_s: u64, cpu: f32, gpu: Option<f32>) -> TelemetrySample {
        TelemetrySample {
            t: t_s * 1000,
            cpu: CpuSample { usage: cpu, per_core: vec![], freq_mhz: 5000.0, temp_c: Some(50.0), power_w: Some(40.0) },
            mem: MemSample { used_mb: 8192.0, total_mb: 32768.0 },
            gpu: gpu.map(|u| GpuSample { usage: Some(u), mem_used_mb: Some(4096.0), mem_total_mb: Some(16384.0), ..Default::default() }),
            fps: None,
            fans: vec![],
            procs: vec![],
            game: None,
            limits: None,
        }
    }

    fn proc(pid: u32, name: &str, cpu: f32, mem_mb: f32) -> ProcSnap {
        ProcSnap { pid, name: name.into(), exe: None, cpu, mem_mb, start_time: 0 }
    }

    const T0: u64 = 1_798_880_400; // a full minute

    #[test]
    fn a_line_survives_the_file() {
        let mut v: Values = [None; COLUMNS];
        v[CPU] = Some(12.34);
        v[RAM] = Some(50.0);
        v[FPS] = Some(141.6);
        let back = parse(&Line::Load(T0, v).to_string()).unwrap();
        v[CPU] = Some(12.3);
        v[FPS] = Some(142.0);
        assert_eq!(back, Line::Load(T0, v));
        let m = Line::Minute(T0, "Ghost\tof, Yotei".into(), vec![Program { name: "a b.exe".into(), cpu: 1.5, mem_mb: 900.0 }]);
        let Some(Line::Minute(_, game, p)) = parse(&m.to_string()) else { panic!() };
        assert_eq!((game.as_str(), p[0].name.as_str(), p[0].cpu, p[0].mem_mb), ("Ghost of, Yotei", "a b.exe", 1.5, 900.0));
    }

    #[test]
    fn a_torn_line_is_left_out() {
        for bad in ["", "L", "L\t17", "L\tx\t1\t2", "P", "P\t1798880400", "P\t1798880400\t\tchrome.exe\t1.0", "?\t1\t2"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ten_seconds_become_one_row_on_the_round_second() {
        let d = temp("row");
        let mut log = LoadLog::new(&d);
        for s in 3..=20 {
            log.feed(&sample(T0 + s, if s < 10 { 10.0 } else { 30.0 }, Some(50.0)), &[]).unwrap();
        }
        let h = history(&d, T0, T0 + 30, 10);
        assert_eq!(h.series[CPU], [Some(10.0), Some(30.0), None], "the third ten seconds are not over");
        assert_eq!(h.series[RAM][0], Some(25.0));
        assert_eq!(h.series[VRAM][0], Some(25.0));
        assert_eq!(h.series[CPU_TEMP][0], Some(50.0));
        assert_eq!(h.recorded_s, 20);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_sleeping_computer_leaves_a_gap() {
        let d = temp("gap");
        let mut log = LoadLog::new(&d);
        log.feed(&sample(T0 + 1, 10.0, None), &[]).unwrap();
        log.feed(&sample(T0 + 3601, 90.0, None), &[]).unwrap();
        log.feed(&sample(T0 + 3610, 90.0, None), &[]).unwrap();
        let h = history(&d, T0, T0 + 3610, 10);
        assert_eq!(h.series[CPU].iter().flatten().count(), 2);
        assert_eq!(h.series[CPU][360], Some(90.0));
        assert!(h.series[GPU].iter().all(|v| v.is_none()));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_minute_lists_the_programs_on_top_by_name() {
        let d = temp("programs");
        let mut log = LoadLog::new(&d);
        let mut procs = vec![proc(0, "System Idle Process", 80.0, 0.0), proc(1, "chrome.exe", 2.0, 500.0), proc(2, "chrome.exe", 1.0, 700.0), proc(3, "big.exe", 0.0, 9000.0)];
        procs.extend((10..30).map(|i| proc(i, &format!("small{i}.exe"), 0.5 + i as f32 / 100.0, 10.0)));
        let mut s = sample(T0, 20.0, None);
        s.game = Some(GameRef { id: "g".into(), name: "Hades".into(), pid: 9 });
        for i in 0..=60 {
            s.t = (T0 + i) * 1000;
            // Busy for half of the minute.
            procs[1].cpu = if i % 2 == 0 { 4.0 } else { 0.0 };
            log.feed(&s, &procs).unwrap();
        }
        let (minutes, used) = programs(&d, T0, T0 + 60);
        assert_eq!(minutes, 1);
        assert_eq!(used.len(), TOP_CPU + TOP_MEM, "the busiest and the ones with the most memory: {used:?}");
        assert_eq!((used[0].name.as_str(), used[0].mem_avg_mb), ("chrome.exe", 1200.0));
        assert!((used[0].cpu_avg - 3.0).abs() < 0.11, "{used:?}");
        assert!(used.iter().any(|p| p.name == "big.exe" && p.mem_max_mb == 9000.0));
        assert!(!used.iter().any(|p| p.name.starts_with("System Idle")));
        assert_eq!(history(&d, T0, T0 + 60, 10).games, [GameSpan { name: "Hades".into(), from: T0, to: T0 + 60 }]);
        let _ = fs::remove_dir_all(&d);
    }

    /// Writes lines the way the recorder does, for the reading tests.
    fn write(d: &Path, lines: &[Line]) {
        for l in lines {
            append(&dir(d), l, 0).unwrap();
        }
    }

    fn load(t: u64, cpu: f32) -> Line {
        let mut v: Values = [None; COLUMNS];
        v[CPU] = Some(cpu);
        Line::Load(t, v)
    }

    fn minute(t: u64, game: &str, p: &[(&str, f32, f32)]) -> Line {
        Line::Minute(t, game.into(), p.iter().map(|(n, c, m)| Program { name: (*n).into(), cpu: *c, mem_mb: *m }).collect())
    }

    #[test]
    fn a_long_stretch_is_averaged_but_its_peak_stays() {
        let d = temp("buckets");
        // Over two days, so two files.
        let day = 86_400;
        write(&d, &[load(T0, 10.0), load(T0 + 10, 100.0), load(T0 + 600, 40.0), load(T0 + day, 20.0), load(T0 + 3 * day, 99.0)]);
        let h = history(&d, T0, T0 + day + 600, 600);
        assert_eq!(h.series[CPU].len(), 145);
        assert_eq!((h.series[CPU][0], h.series[CPU][1], h.series[CPU][2], h.series[CPU][144]), (Some(55.0), Some(40.0), None, Some(20.0)));
        assert_eq!(h.stats[CPU], Stat { avg: Some(42.5), max: Some(100.0) });
        assert_eq!(h.stats[GPU], Stat::default());
        assert_eq!(h.recorded_s, 40);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn programs_are_ranked_by_the_work_they_did() {
        let d = temp("rank");
        write(
            &d,
            &[
                minute(T0, "", &[("steady.exe", 10.0, 100.0), ("burst.exe", 15.0, 50.0)]),
                minute(T0 + 60, "", &[("steady.exe", 12.0, 300.0)]),
                minute(T0 + 120, "", &[("later.exe", 90.0, 1.0)]),
            ],
        );
        let (minutes, used) = programs(&d, T0, T0 + 120);
        assert_eq!(minutes, 2);
        assert_eq!(used.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["steady.exe", "burst.exe"]);
        assert_eq!(used[0], ProgramUse { name: "steady.exe".into(), cpu_avg: 11.0, cpu_max: 12.0, mem_avg_mb: 200.0, mem_max_mb: 300.0 });
        assert_eq!(used[1].cpu_avg, 7.5, "a minute it is not listed in counts as none");
        assert_eq!(used[1].mem_avg_mb, 50.0, "but its memory does not");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_game_is_one_stretch_until_it_stops() {
        let d = temp("games");
        let m = |i: u64, g: &str| minute(T0 + i * 60, g, &[("a.exe", 1.0, 1.0)]);
        write(&d, &[m(0, ""), m(1, "Hades"), m(2, "Hades"), m(3, ""), m(4, "Hades"), m(5, "Doom")]);
        let g = history(&d, T0, T0 + 360, 60).games;
        assert_eq!(g.iter().map(|g| (g.name.as_str(), (g.from - T0) / 60, (g.to - T0) / 60)).collect::<Vec<_>>(), [("Hades", 1, 3), ("Hades", 4, 5), ("Doom", 5, 6)]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn old_days_go_and_other_files_stay() {
        let d = temp("prune");
        let l = dir(&d);
        fs::create_dir_all(&l).unwrap();
        for f in ["load-2026-11-01.tsv", "load-2026-12-20.tsv", "notes.txt"] {
            fs::write(l.join(f), "x").unwrap();
        }
        prune(&l, T0, 0); // 2027-01-02
        let mut left: Vec<String> = fs::read_dir(&l).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, ["load-2026-12-20.tsv", "notes.txt"]);
        clear(&d).unwrap();
        assert!(l.join("notes.txt").exists() && !l.join("load-2026-12-20.tsv").exists());
        clear(&temp("none")).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    #[ignore = "writes a full month, about 20 MB"]
    fn a_month_opens_fast_enough() {
        let d = temp("month");
        fs::create_dir_all(dir(&d)).unwrap();
        let from = 1_796_083_200u64; // midnight, UTC
        let names = ["Cyberpunk2077.exe", "chrome.exe", "Code.exe", "Discord.exe", "steamwebhelper.exe", "explorer.exe", "MsMpEng.exe", "msedgewebview2.exe"];
        for day in 0..30 {
            let start = from + day * 86_400;
            let mut text = String::new();
            for t in (start..start + 86_400).step_by(10) {
                text += &format!("L\t{t}\t{}\t94.5\t47.1\t68.2\t66.1\t62\t112\t287\t118\n", t % 100);
                if t % 60 == 0 {
                    text += &format!("P\t{t}\tCyberpunk 2077");
                    names.iter().for_each(|n| text += &format!("\t{n}\t12.5\t1024"));
                    text.push('\n');
                }
            }
            fs::write(dir(&d).join(format!("load-{}.tsv", day_of(start, 0))), text).unwrap();
        }
        let size: u64 = fs::read_dir(dir(&d)).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
        let (to, started) = (from + 30 * 86_400, std::time::Instant::now());
        let h = history(&d, from, to, 7200);
        let load = started.elapsed();
        let (minutes, _) = programs(&d, from, to);
        println!("{} MB, load {load:?}, programs {:?}", size / 1_000_000, started.elapsed() - load);
        assert_eq!((h.recorded_s, h.games.len(), minutes), (30 * 86_400, 1, 30 * 1440));
        let _ = fs::remove_dir_all(&d);
    }
}
