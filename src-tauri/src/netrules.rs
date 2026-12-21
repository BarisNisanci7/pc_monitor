//! Per-app network rules: an upload limit (Windows QoS policy) and "no internet" (outbound
//! firewall rule). The elevated bridge makes the Windows objects; this side keeps the wanted
//! set in the settings, decides which rules are in force (some only during a game session)
//! and remembers in a journal file that rules may be in effect, so leftovers from a crash are
//! removed the next time the bridge runs.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MAX_RULES: usize = 50;
pub const MIN_KBPS: u32 = 64;
pub const MAX_KBPS: u32 = 1_000_000;
const JOURNAL: &str = "netrules.active";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NetRule {
    /// Executable file name ("steam.exe"); the QoS policy matches on it.
    pub app: String,
    /// Full path, needed for the firewall rule; empty when unknown.
    pub path: String,
    /// Upload limit in kbit/s; None = no limit.
    pub upload_kbps: Option<u32>,
    /// Outbound traffic blocked.
    pub blocked: bool,
    /// Only while a game session runs.
    pub in_game_only: bool,
}

fn valid_exe_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= 124
        && lower.ends_with(".exe")
        && name.chars().all(|c| c.is_alphanumeric() || " ._-+()[]".contains(c))
}

/// Our own processes and Windows' core ones must keep their network.
fn protected(name: &str) -> bool {
    const P: &[&str] = &["pc-monitor.exe", "pcmbridge.exe", "svchost.exe", "system", "lsass.exe", "services.exe", "wininit.exe", "csrss.exe"];
    P.contains(&name.to_ascii_lowercase().as_str())
}

pub fn validate(rules: &[NetRule]) -> Result<(), String> {
    if rules.len() > MAX_RULES {
        return Err(format!("En fazla {MAX_RULES} ağ kuralı olabilir"));
    }
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_ascii_lowercase();
    let mut seen = std::collections::HashSet::new();
    for r in rules {
        if !valid_exe_name(&r.app) {
            return Err(format!("Geçersiz uygulama adı: {}", r.app));
        }
        if protected(&r.app) {
            return Err(format!("{} için ağ kuralı konamaz", r.app));
        }
        if !seen.insert(r.app.to_ascii_lowercase()) {
            return Err(format!("{} için zaten bir kural var", r.app));
        }
        if let Some(k) = r.upload_kbps {
            if !(MIN_KBPS..=MAX_KBPS).contains(&k) {
                return Err(format!("Yükleme sınırı {MIN_KBPS} ile {MAX_KBPS} kbit/s arasında olmalı"));
            }
        }
        if r.blocked {
            let p = Path::new(&r.path);
            let file_ok = p.file_name().and_then(|f| f.to_str()).is_some_and(|f| f.eq_ignore_ascii_case(&r.app));
            if !p.is_absolute() || !file_ok {
                return Err(format!("{}: interneti kesmek için uygulamanın tam yolu gerekir", r.app));
            }
            if r.path.to_ascii_lowercase().starts_with(&(windir.clone() + "\\")) {
                return Err("Windows bileşenlerinin interneti kesilemez".into());
            }
            if r.path.contains(['\t', '\n', '\r']) {
                return Err("Geçersiz dosya yolu".into());
            }
        }
    }
    Ok(())
}

/// The lines the bridge takes for the rules in force now (pure; unit-tested):
/// "q\t<exe>\t<bits per second>" and "b\t<path>", in a stable order.
pub fn lines(rules: &[NetRule], game_running: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    for r in rules.iter().filter(|r| !r.in_game_only || game_running) {
        if let Some(k) = r.upload_kbps {
            out.push(format!("q\t{}\t{}", r.app, k as u64 * 1000));
        }
        if r.blocked && !r.path.is_empty() {
            out.push(format!("b\t{}", r.path));
        }
    }
    out.sort();
    out.join("\n")
}

/// Sends the rules in force to the bridge when needed and keeps the journal in step.
/// Returns an error to log when the bridge refused the set.
pub fn sync(bridge: &crate::bridge::Bridge, data_dir: &Path, rules: &[NetRule], game_running: bool) -> Option<String> {
    let wanted = lines(rules, game_running);
    let journal = data_dir.join(JOURNAL);
    // Nothing wanted and nothing left behind: no need to start PowerShell in the bridge.
    if wanted.is_empty() && !journal.exists() {
        return None;
    }
    match bridge.sync_net_rules(&wanted)? {
        Ok(()) => {
            if wanted.is_empty() {
                let _ = std::fs::remove_file(&journal);
            } else {
                let _ = std::fs::write(&journal, &wanted);
            }
            None
        }
        Err(e) => Some(e),
    }
}
