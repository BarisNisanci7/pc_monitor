//! Timed benchmark capture: per-second system samples + frame times, saved as JSON and CSV.

use crate::telemetry::TelemetrySample;
use crate::util::{load_json, now_ms, safe_name, save_json};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FpsStats {
    pub avg: f32,
    pub min: f32,
    pub max: f32,
    pub low1: f32,
    pub low01: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub frames: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub t: f32,
    pub fps: Option<f32>,
    pub cpu: f32,
    pub gpu: Option<f32>,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub cpu_power_w: Option<f32>,
    pub vram_mb: Option<f32>,
    pub ram_mb: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub label: String,
    pub game: Option<String>,
    pub created_at: u64,
    pub duration_s: f32,
    pub fps: Option<FpsStats>,
    pub avg_cpu: f32,
    pub avg_gpu: Option<f32>,
    pub max_cpu_temp_c: Option<f32>,
    pub max_gpu_temp_c: Option<f32>,
    pub avg_gpu_power_w: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BenchResult {
    #[serde(flatten)]
    pub summary: Summary,
    pub samples: Vec<Row>,
    pub frametimes: Vec<f32>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BenchState {
    pub running: bool,
    pub elapsed_s: f32,
    pub total_s: f32,
    pub label: String,
}

pub struct Run {
    pub label: String,
    pub total_s: f32,
    pub started: Instant,
    pub created_at: u64,
    pub game: Option<String>,
    pub frametimes: Vec<f32>,
    pub rows: Vec<Row>,
}

impl Run {
    pub fn new(seconds: u32, label: &str) -> Self {
        Self {
            label: if label.trim().is_empty() { "Benchmark".into() } else { label.trim().into() },
            total_s: seconds.clamp(5, 600) as f32,
            started: Instant::now(),
            created_at: now_ms(),
            game: None,
            frametimes: Vec::new(),
            rows: Vec::new(),
        }
    }

    pub fn state(&self) -> BenchState {
        BenchState {
            running: true,
            elapsed_s: self.started.elapsed().as_secs_f32().min(self.total_s),
            total_s: self.total_s,
            label: self.label.clone(),
        }
    }

    pub fn push(&mut self, s: &TelemetrySample, frames: &[f32]) {
        if self.game.is_none() {
            self.game = s.game.as_ref().map(|g| g.name.clone()).or_else(|| s.fps.as_ref().map(|f| f.process.clone()));
        }
        self.frametimes.extend_from_slice(frames);
        self.rows.push(Row {
            t: self.started.elapsed().as_secs_f32(),
            fps: s.fps.as_ref().map(|f| f.fps),
            cpu: s.cpu.usage,
            gpu: s.gpu.as_ref().and_then(|g| g.usage),
            cpu_temp_c: s.cpu.temp_c,
            gpu_temp_c: s.gpu.as_ref().and_then(|g| g.temp_c),
            gpu_power_w: s.gpu.as_ref().and_then(|g| g.power_w),
            cpu_power_w: s.cpu.power_w,
            vram_mb: s.gpu.as_ref().and_then(|g| g.mem_used_mb),
            ram_mb: s.mem.used_mb,
        });
    }

    pub fn done(&self) -> bool {
        self.started.elapsed().as_secs_f32() >= self.total_s
    }
}

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f32 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn fps_stats(frametimes: &[f32]) -> Option<FpsStats> {
    let ft: Vec<f32> = frametimes.iter().cloned().filter(|f| *f > 0.05 && *f < 5000.0).collect();
    if ft.len() < 10 {
        return None;
    }
    let total: f32 = ft.iter().sum();
    let mut sorted = ft.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // "x% low" = average FPS over the slowest x% of frames.
    let low = |frac: f32| {
        let n = ((sorted.len() as f32 * frac).ceil() as usize).max(1);
        let worst = &sorted[sorted.len() - n..];
        1000.0 / (worst.iter().sum::<f32>() / n as f32)
    };
    Some(FpsStats {
        avg: ft.len() as f32 * 1000.0 / total,
        min: 1000.0 / sorted[sorted.len() - 1],
        max: 1000.0 / sorted[0],
        low1: low(0.01),
        low01: low(0.001),
        p50_ms: percentile(&sorted, 0.50),
        p95_ms: percentile(&sorted, 0.95),
        p99_ms: percentile(&sorted, 0.99),
        frames: ft.len() as u32,
    })
}

fn avg_opt(it: impl Iterator<Item = Option<f32>>) -> Option<f32> {
    let v: Vec<f32> = it.flatten().collect();
    if v.is_empty() { None } else { Some(v.iter().sum::<f32>() / v.len() as f32) }
}
fn max_opt(it: impl Iterator<Item = Option<f32>>) -> Option<f32> {
    it.flatten().fold(None, |a, v| Some(a.map_or(v, |x: f32| x.max(v))))
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("benchmarks")
}

fn opt(v: Option<f32>) -> String {
    v.map(|x| format!("{x:.2}")).unwrap_or_default()
}

/// Computes statistics and writes `<id>.json`, `<id>_samples.csv`, `<id>_frametimes.csv`.
pub fn finish(data_dir: &Path, run: Run) -> Result<String, String> {
    let id = format!("bm-{}-{}", run.created_at, safe_name(&run.label).to_lowercase());
    let out = dir(data_dir);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let n = run.rows.len().max(1) as f32;
    let summary = Summary {
        id: id.clone(),
        label: run.label.clone(),
        game: run.game.clone(),
        created_at: run.created_at,
        duration_s: run.started.elapsed().as_secs_f32().min(run.total_s),
        fps: fps_stats(&run.frametimes),
        avg_cpu: run.rows.iter().map(|r| r.cpu).sum::<f32>() / n,
        avg_gpu: avg_opt(run.rows.iter().map(|r| r.gpu)),
        max_cpu_temp_c: max_opt(run.rows.iter().map(|r| r.cpu_temp_c)),
        max_gpu_temp_c: max_opt(run.rows.iter().map(|r| r.gpu_temp_c)),
        avg_gpu_power_w: avg_opt(run.rows.iter().map(|r| r.gpu_power_w)),
    };

    let mut csv = String::from("t_s,fps,cpu_pct,gpu_pct,cpu_temp_c,gpu_temp_c,gpu_power_w,cpu_power_w,vram_mb,ram_mb\n");
    for r in &run.rows {
        csv.push_str(&format!(
            "{:.1},{},{:.1},{},{},{},{},{},{},{:.0}\n",
            r.t, opt(r.fps), r.cpu, opt(r.gpu), opt(r.cpu_temp_c), opt(r.gpu_temp_c),
            opt(r.gpu_power_w), opt(r.cpu_power_w), opt(r.vram_mb), r.ram_mb
        ));
    }
    fs::write(out.join(format!("{id}_samples.csv")), csv).map_err(|e| e.to_string())?;
    if !run.frametimes.is_empty() {
        let mut ft = String::from("frame,frametime_ms\n");
        for (i, f) in run.frametimes.iter().enumerate() {
            ft.push_str(&format!("{i},{f:.3}\n"));
        }
        fs::write(out.join(format!("{id}_frametimes.csv")), ft).map_err(|e| e.to_string())?;
    }

    // The JSON keeps a plot-sized frametime series; the CSV has every frame.
    let step = (run.frametimes.len() / 4000).max(1);
    let frametimes: Vec<f32> = run.frametimes.chunks(step).map(|c| c.iter().cloned().fold(0.0, f32::max)).collect();
    save_json(&out.join(format!("{id}.json")), &BenchResult { summary, samples: run.rows, frametimes })?;
    Ok(id)
}

pub fn list(data_dir: &Path) -> Vec<Summary> {
    let mut out: Vec<Summary> = fs::read_dir(dir(data_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
        .filter_map(|e| load_json::<BenchResult>(&e.path()).map(|r| r.summary))
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.created_at));
    out
}

pub fn get(data_dir: &Path, id: &str) -> Result<BenchResult, String> {
    load_json(&dir(data_dir).join(format!("{}.json", safe_name(id)))).ok_or_else(|| "Benchmark bulunamadı".into())
}

pub fn delete(data_dir: &Path, id: &str) -> Result<(), String> {
    let id = safe_name(id);
    for suffix in [".json", "_samples.csv", "_frametimes.csv"] {
        let _ = fs::remove_file(dir(data_dir).join(format!("{id}{suffix}")));
    }
    Ok(())
}
