//! Update check: asks GitHub for the latest published release and reports it when it is newer
//! than this build. Read-only: nothing is downloaded or installed; the user opens the release page.
//! Uses the curl.exe that ships with Windows 10 1803+ / 11, so no HTTP / TLS crates are needed.

use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;

const REPO: &str = "BarisNisanci7/pc_monitor";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub url: String,
    pub notes: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// "v0.1.2" / "0.1.2" -> [0, 1, 2]; anything after a '-' or '+' is ignored.
pub fn parse_version(s: &str) -> Option<Vec<u64>> {
    let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let parts: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| !p.is_empty())
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut a), Some(mut b)) => {
            let n = a.len().max(b.len());
            a.resize(n, 0);
            b.resize(n, 0);
            a > b
        }
        _ => false,
    }
}

/// Only pages of this repository's releases may be opened from the update banner.
pub fn is_release_url(url: &str) -> bool {
    let prefix = format!("https://github.com/{REPO}/releases/");
    url.starts_with(&prefix) && !url.contains(char::is_whitespace) && !url.contains('"')
}

pub fn check() -> Result<Option<UpdateInfo>, String> {
    let curl = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()) + "\\System32\\curl.exe";
    let out = Command::new(curl)
        .args([
            "-sS",
            "-L",
            "--max-time",
            "10",
            "-H",
            "Accept: application/vnd.github+json",
            "-A",
            "pc-monitor-update-check",
            &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl çalıştırılamadı: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let rel: Release = serde_json::from_slice(&out.stdout).map_err(|_| "GitHub yanıtı okunamadı".to_string())?;
    let current = env!("CARGO_PKG_VERSION");
    if rel.draft || rel.prerelease || !is_newer(&rel.tag_name, current) || !is_release_url(&rel.html_url) {
        return Ok(None);
    }
    let notes: String = rel.body.unwrap_or_default().chars().take(1500).collect();
    Ok(Some(UpdateInfo {
        version: rel.tag_name.trim_start_matches(['v', 'V']).to_string(),
        current: current.to_string(),
        url: rel.html_url,
        notes,
    }))
}

pub fn open_release_page(url: &str) -> Result<(), String> {
    if !is_release_url(url) {
        return Err("Geçersiz adres".into());
    }
    // explorer.exe hands the URL to the default browser, in the user's own (non-elevated) session.
    Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("v0.1.2", "0.1.1"));
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.1.1.0", "0.1.1"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("v0.1.2-beta", "0.1.2"));
        assert!(!is_newer("abc", "0.1.1"));
    }

    /// Network: `cargo test live_check -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_check() {
        let rel = check();
        println!("{rel:?}");
        assert!(rel.is_ok());
    }

    #[test]
    fn release_url_guard() {
        assert!(is_release_url("https://github.com/BarisNisanci7/pc_monitor/releases/tag/v0.1.1"));
        assert!(!is_release_url("https://github.com/other/repo/releases/tag/v1"));
        assert!(!is_release_url("https://github.com/BarisNisanci7/pc_monitor/releases/ x"));
        assert!(!is_release_url("file:///C:/Windows/System32/calc.exe"));
    }
}
