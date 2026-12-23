//! Error log: background errors, crashes and UI errors, one text file per day under
//! `<data>/logs`. Stays on this computer; it is what the user sends when something breaks.

use crate::sensorlog::{local_offset_ms, local_stamp};
use crate::util::now_ms;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

const KEEP_DAYS: u64 = 14;
/// A runaway error cannot fill the disk.
const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// The same message again within this time is counted, not written.
const REPEAT_MS: u64 = 60_000;
const PREFIX: &str = "pc-monitor-";

struct Log {
    dir: PathBuf,
    last: String,
    last_at: u64,
    repeats: u32,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("logs")
}

impl Log {
    fn append(&self, now: u64, line: &str) -> std::io::Result<()> {
        let (day, time) = local_stamp(now, local_offset_ms());
        fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(format!("{PREFIX}{day}.log"));
        if fs::metadata(&path).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
            return Ok(());
        }
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(f, "{time}  {line}")
    }

    fn write(&mut self, now: u64, line: &str) {
        if line == self.last && now.saturating_sub(self.last_at) < REPEAT_MS {
            self.repeats += 1;
            return;
        }
        if self.repeats > 0 {
            let _ = self.append(now, &format!("(son ileti {} kez daha yinelendi)", self.repeats));
        }
        self.repeats = 0;
        self.last = line.to_string();
        self.last_at = now;
        let _ = self.append(now, line);
    }
}

/// Starts the log and routes Rust panics into it. Errors before this only reach stderr.
pub fn init(data_dir: &Path) {
    let dir = dir(data_dir);
    prune(&dir);
    *LOG.lock().unwrap() = Some(Log { dir, last: String::new(), last_at: 0, repeats: 0 });
    write("BİLGİ", &format!("PC Monitor {} başladı", env!("CARGO_PKG_VERSION")));
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        write("ÇÖKME", &format!("[{thread}] {info}"));
        default(info);
    }));
}

fn write(level: &str, msg: &str) {
    let msg: String = msg.trim().chars().take(6000).collect();
    // try_lock: a panic while the log is held must not hang the panic hook.
    if let Ok(mut g) = LOG.try_lock() {
        if let Some(log) = g.as_mut() {
            // Continuation lines are indented so every entry starts with its time.
            log.write(now_ms(), &format!("{level}  {}", msg.replace("\r\n", "\n").replace('\n', "\r\n    ")));
        }
    }
}

/// An error nobody is there to see: written to the log (and to stderr for development).
pub fn error(msg: impl AsRef<str>) {
    eprintln!("{}", msg.as_ref());
    write("HATA", msg.as_ref());
}

fn prune(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let cutoff = SystemTime::now() - Duration::from_secs(KEEP_DAYS * 86_400);
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with(PREFIX) && name.ends_with(".log") && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < cutoff) {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_errors_are_counted_not_repeated() {
        let dir = std::env::temp_dir().join(format!("pcm-errlog-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut log = Log { dir: dir.clone(), last: String::new(), last_at: 0, repeats: 0 };
        let t = 1_800_000_000_000;
        for i in 0..5 {
            log.write(t + i * 1000, "HATA  a");
        }
        log.write(t + 6000, "HATA  b");
        log.write(t + 6000 + REPEAT_MS, "HATA  b");
        let text: String = fs::read_dir(&dir).unwrap().flatten().map(|e| fs::read_to_string(e.path()).unwrap()).collect();
        assert_eq!(text.matches("HATA  a").count(), 1);
        assert!(text.contains("4 kez daha"));
        assert_eq!(text.matches("HATA  b").count(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
