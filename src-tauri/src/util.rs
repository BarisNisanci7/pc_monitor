use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Checks `done` a few times a second until it is true or `limit` has passed.
pub fn wait_until(limit: Duration, done: impl Fn() -> bool) -> bool {
    let until = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

pub fn process_running(name: &str) -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let found = sys.processes().values().any(|p| p.name().eq_ignore_ascii_case(name));
    found
}

pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Writes through a temp file so a crash never leaves a half-written state file.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    // Flushed before the rename: otherwise a power cut can leave the new name on an empty file.
    fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all()))
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("bak.json")
}

/// save_json plus a second copy ("x.bak.json") that repair_json can fall back to.
pub fn save_json_backed<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    save_json(path, value)?;
    if let Err(e) = save_json(&backup_path(path), value) {
        crate::errlog::error(format!("yedek yazılamadı: {e}"));
    }
    Ok(())
}

/// A state file that could not be read at startup, for the banner in the main window.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LoadProblem {
    /// Plain file name, e.g. "settings.json".
    pub file: String,
    /// True when the backup copy was good and is in use again.
    pub restored: bool,
    /// Where the unreadable file was moved to.
    pub saved_as: Option<String>,
}

/// Run once at startup, before the file is loaded. An unreadable file is moved aside (never
/// overwritten) and its backup put in its place. A missing file is a fresh start, not a problem.
pub fn repair_json<T: DeserializeOwned>(path: &Path) -> Option<LoadProblem> {
    if !path.exists() {
        return None;
    }
    let backup = backup_path(path);
    if load_json::<T>(path).is_some() {
        if !backup.exists() {
            let _ = fs::copy(path, &backup);
        }
        return None;
    }
    let aside = path.with_extension(format!("corrupt-{}.json", now_ms()));
    let moved = fs::rename(path, &aside).is_ok();
    let restored = moved && load_json::<T>(&backup).is_some() && fs::copy(&backup, path).is_ok();
    Some(LoadProblem {
        file: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        restored,
        saved_as: moved.then(|| aside.display().to_string()),
    })
}

/// Makes an arbitrary string safe to use as a single path component.
pub fn safe_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '.').to_string();
    if trimmed.is_empty() { "x".into() } else { trimmed }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn parse_mask(s: &str) -> Result<usize, String> {
    let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    usize::from_str_radix(t, 16).map_err(|_| format!("Geçersiz çekirdek maskesi: {s}"))
}

pub fn fmt_mask(mask: u64) -> String {
    format!("0x{mask:x}")
}

/// Case-insensitive "is `path` inside `dir`" for Windows paths.
pub fn path_is_under(path: &Path, dir: &Path) -> bool {
    let p = path.to_string_lossy().to_lowercase().replace('/', "\\");
    let mut d = dir.to_string_lossy().to_lowercase().replace('/', "\\");
    if d.is_empty() {
        return false;
    }
    if !d.ends_with('\\') {
        d.push('\\');
    }
    p.starts_with(&d)
}

pub fn open_in_explorer(path: &Path) -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Recursive copy; returns (files, bytes). Files larger than `max_file` bytes are skipped.
pub fn copy_tree(src: &Path, dst: &Path, max_file: u64) -> Result<(u64, u64), String> {
    let mut files = 0;
    let mut bytes = 0;
    if src.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        bytes = fs::copy(src, dst).map_err(|e| format!("{}: {e}", src.display()))?;
        return Ok((1, bytes));
    }
    for entry in walkdir::WalkDir::new(src).follow_links(false) {
        let entry = entry.map_err(|e| e.to_string())?;
        let rel = entry.path().strip_prefix(src).map_err(|e| e.to_string())?;
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        } else if entry.file_type().is_file() {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if len > max_file {
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(entry.path(), &target).map_err(|e| format!("{}: {e}", entry.path().display()))?;
            files += 1;
            bytes += len;
        }
    }
    Ok((files, bytes))
}

pub fn tree_stats(dir: &Path) -> (u64, u64) {
    let mut files = 0;
    let mut bytes = 0;
    for entry in walkdir::WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if entry.file_type().is_file() {
            files += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (files, bytes)
}
