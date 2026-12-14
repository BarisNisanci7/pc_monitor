//! Sensor log: one CSV row per telemetry sample, one file per day under `<data>/sensor-logs`,
//! files older than KEEP_DAYS removed. Also writes the in-memory history on demand.

use crate::telemetry::TelemetrySample;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const KEEP_DAYS: u64 = 14;
const PREFIX: &str = "telemetry-";

pub const HEADER: &str = "time,cpu_pct,cpu_temp_c,cpu_power_w,cpu_limit_w,cpu_limited_by,cpu_freq_mhz,\
gpu_pct,gpu_temp_c,gpu_hotspot_c,gpu_power_w,gpu_clock_mhz,vram_mb,ram_mb,fps,fps_low1,game";

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("sensor-logs")
}

/// Local time minus UTC, in ms (recomputed now and then: it changes with daylight saving).
pub fn local_offset_ms() -> i64 {
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    let (mut l, mut u) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    unsafe {
        GetLocalTime(&mut l);
        GetSystemTime(&mut u);
    }
    let ms = |s: &windows_sys::Win32::Foundation::SYSTEMTIME| {
        days_from_civil(s.wYear as i64, s.wMonth as i64, s.wDay as i64) * 86_400_000
            + s.wHour as i64 * 3_600_000
            + s.wMinute as i64 * 60_000
            + s.wSecond as i64 * 1000
    };
    // Round to the minute: the two calls may straddle a second.
    ((ms(&l) - ms(&u)) as f64 / 60_000.0).round() as i64 * 60_000
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

/// ("2026-12-14", "2026-12-14 20:53:37") for a unix-ms time in local time.
pub fn local_stamp(t_ms: u64, offset_ms: i64) -> (String, String) {
    let t = t_ms as i64 + offset_ms;
    let (y, m, d) = civil_from_days(t.div_euclid(86_400_000));
    let s = t.rem_euclid(86_400_000) / 1000;
    let date = format!("{y:04}-{m:02}-{d:02}");
    let full = format!("{date} {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    (date, full)
}

fn num(v: Option<f32>, decimals: usize) -> String {
    v.filter(|x| x.is_finite()).map(|x| format!("{x:.decimals$}")).unwrap_or_default()
}

/// Commas, quotes and line breaks cannot break the row.
fn text(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\"").replace(['\n', '\r'], " "))
    } else {
        s.to_string()
    }
}

pub fn row(s: &TelemetrySample, offset_ms: i64) -> String {
    let (_, time) = local_stamp(s.t, offset_ms);
    let g = s.gpu.as_ref();
    let l = s.limits.as_ref();
    [
        time,
        num(Some(s.cpu.usage), 1),
        num(s.cpu.temp_c, 1),
        num(s.cpu.power_w, 1),
        num(l.and_then(|l| l.power_limit_w), 0),
        l.and_then(|l| l.reason).unwrap_or("").to_string(),
        num(Some(s.cpu.freq_mhz), 0),
        num(g.and_then(|g| g.usage), 1),
        num(g.and_then(|g| g.temp_c), 1),
        num(g.and_then(|g| g.hotspot_c), 1),
        num(g.and_then(|g| g.power_w), 1),
        num(g.and_then(|g| g.core_clock_mhz), 0),
        num(g.and_then(|g| g.mem_used_mb), 0),
        num(Some(s.mem.used_mb), 0),
        num(s.fps.as_ref().map(|f| f.fps), 1),
        num(s.fps.as_ref().map(|f| f.low1), 1),
        text(s.game.as_ref().map(|g| g.name.as_str()).unwrap_or("")),
    ]
    .join(",")
}

/// Continuous log, one file per local day.
pub struct SensorLog {
    dir: PathBuf,
    day: String,
    out: Option<BufWriter<File>>,
    offset_ms: i64,
    offset_at: u64,
}

impl SensorLog {
    pub fn new(data_dir: &Path) -> Self {
        Self { dir: dir(data_dir), day: String::new(), out: None, offset_ms: 0, offset_at: 0 }
    }

    pub fn write(&mut self, s: &TelemetrySample) -> std::io::Result<()> {
        if self.offset_at == 0 || s.t.saturating_sub(self.offset_at) > 600_000 {
            self.offset_ms = local_offset_ms();
            self.offset_at = s.t;
        }
        let (day, _) = local_stamp(s.t, self.offset_ms);
        if self.out.is_none() || day != self.day {
            self.close();
            fs::create_dir_all(&self.dir)?;
            prune(&self.dir, KEEP_DAYS);
            let path = self.dir.join(format!("{PREFIX}{day}.csv"));
            let fresh = fs::metadata(&path).map(|m| m.len() == 0).unwrap_or(true);
            let mut out = BufWriter::new(OpenOptions::new().create(true).append(true).open(&path)?);
            if fresh {
                writeln!(out, "{HEADER}")?;
            }
            self.out = Some(out);
            self.day = day;
        }
        let out = self.out.as_mut().unwrap();
        writeln!(out, "{}", row(s, self.offset_ms))?;
        out.flush() // one row a second: keep the file readable while it grows
    }

    pub fn close(&mut self) {
        if let Some(mut o) = self.out.take() {
            let _ = o.flush();
        }
    }
}

/// Removes daily logs not written for `keep_days`.
pub fn prune(dir: &Path, keep_days: u64) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let cutoff = SystemTime::now() - Duration::from_secs(keep_days * 86_400);
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !(name.starts_with(PREFIX) && name.ends_with(".csv")) {
            continue;
        }
        if e.metadata().and_then(|m| m.modified()).map(|t| t < cutoff).unwrap_or(false) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Writes the given samples to `<dir>/export-<local time>.csv` and returns the path.
pub fn export(data_dir: &Path, samples: &[TelemetrySample]) -> Result<PathBuf, String> {
    if samples.is_empty() {
        return Err("Henüz telemetri verisi yok".into());
    }
    let offset = local_offset_ms();
    let d = dir(data_dir);
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let (_, stamp) = local_stamp(samples[samples.len() - 1].t, offset);
    let path = d.join(format!("export-{}.csv", stamp.replace([' ', ':'], "-")));
    let mut body = String::from(HEADER);
    body.push('\n');
    for s in samples {
        body.push_str(&row(s, offset));
        body.push('\n');
    }
    fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        for z in [-1000, 0, 10_957, 20_801, 21_000, 60_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m as i64, d as i64), z);
        }
        // 2026-12-14 17:53:37 UTC, shown in UTC+3.
        let t = (days_from_civil(2026, 12, 14) * 86_400 + 17 * 3600 + 53 * 60 + 37) as u64 * 1000;
        assert_eq!(local_stamp(t, 3 * 3_600_000), ("2026-12-14".into(), "2026-12-14 20:53:37".into()));
        // Crossing midnight moves the day.
        assert_eq!(local_stamp(t + 4 * 3_600_000, 3 * 3_600_000).0, "2026-12-15");
    }

    #[test]
    fn csv_text_is_quoted() {
        assert_eq!(text("Cyberpunk 2077"), "Cyberpunk 2077");
        assert_eq!(text("A, \"B\""), "\"A, \"\"B\"\"\"");
        assert_eq!(num(None, 1), "");
        assert_eq!(num(Some(f32::NAN), 1), "");
        assert_eq!(num(Some(45.04), 1), "45.0");
    }
}
