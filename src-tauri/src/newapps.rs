//! Tells when a program goes on the internet for the first time. The first days only learn
//! what is normal on this computer. Reads the bridge's traffic list; blocks nothing itself.

use crate::bridge::NetApp;
use crate::util::{load_json, path_is_under, save_json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const LEARN_MS: u64 = 3 * 86_400_000;
const KEEP_MS: u64 = 14 * 86_400_000;
const KEEP: usize = 50;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewApp {
    pub name: String,
    pub path: Option<String>,
    pub at: u64,
    /// Where it connected to first.
    pub remote: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Store {
    /// 0 until the first traffic is seen.
    learn_until: u64,
    /// Lower-case file names: a program that updates into a new folder is not new.
    known: BTreeSet<String>,
    recent: Vec<NewApp>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NewAppsView {
    /// Learning ends at this time (unix ms); None once it is over, 0 = not started.
    pub learning_until: Option<u64>,
    pub apps: Vec<NewApp>,
}

#[derive(Default)]
pub struct NewApps {
    path: Option<PathBuf>,
    windows: PathBuf,
    store: Store,
    /// Not notified yet (a game is running or notifications are off).
    pending: Vec<String>,
}

impl NewApps {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("net_known.json");
        Self {
            store: load_json(&path).unwrap_or_default(),
            path: Some(path),
            windows: std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()),
            pending: vec![],
        }
    }

    fn save(&self) {
        if let Some(p) = &self.path {
            if let Err(e) = save_json(p, &self.store) {
                crate::errlog::error(format!("bilinen uygulamalar kaydı: {e}"));
            }
        }
    }

    /// Returns true when something new was noticed (not while learning).
    pub fn feed(&mut self, apps: &[NetApp], now: u64) -> bool {
        let mut changed = false;
        let mut news = false;
        for a in apps {
            let Some(conn) = a.conns.iter().find(|c| c.public && c.rx_total + c.tx_total > 0) else { continue };
            let key = a.name.to_lowercase();
            // Names still being looked up, and installers' throw-away copies.
            if key.is_empty() || key.starts_with("pid ") || key.ends_with(".tmp") || self.store.known.contains(&key) {
                continue;
            }
            if a.path.as_deref().is_some_and(|p| path_is_under(Path::new(p), &self.windows)) {
                continue;
            }
            if self.store.learn_until == 0 {
                self.store.learn_until = now + LEARN_MS;
            }
            self.store.known.insert(key);
            changed = true;
            if now >= self.store.learn_until {
                news = true;
                self.pending.push(a.name.clone());
                self.store.recent.insert(0, NewApp { name: a.name.clone(), path: a.path.clone(), at: now, remote: conn.host.clone().or_else(|| Some(conn.addr.clone())) });
            }
        }
        if changed {
            self.store.recent.retain(|r| r.at + KEEP_MS > now);
            self.store.recent.truncate(KEEP);
            self.save();
        }
        news
    }

    pub fn view(&self, now: u64) -> NewAppsView {
        NewAppsView { learning_until: (now < self.store.learn_until || self.store.learn_until == 0).then_some(self.store.learn_until), apps: self.store.recent.clone() }
    }

    /// Takes one app (or, with None, all of them) off the list; they stay known.
    pub fn dismiss(&mut self, name: Option<&str>) {
        self.store.recent.retain(|r| name.is_some_and(|n| r.name != n));
        self.save();
    }

    /// Notification text for what is waiting, once.
    pub fn take_notice(&mut self) -> Option<String> {
        let names = std::mem::take(&mut self.pending);
        let en = crate::i18n::en();
        match names.as_slice() {
            [] => None,
            [one] => Some(if en { format!("{one} went on the internet for the first time. See the Network page.") } else { format!("{one} ilk kez internete bağlandı. Ağ sayfasından bakabilirsiniz.") }),
            many => {
                let shown = many.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
                let dots = if many.len() > 4 { "…" } else { "" };
                Some(if en { format!("{} apps went on the internet for the first time: {shown}{dots}", many.len()) } else { format!("{} uygulama ilk kez internete bağlandı: {shown}{dots}", many.len()) })
            }
        }
    }
}

pub const TITLE: &str = "PC Monitor — yeni uygulama internette";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::NetConn;

    fn app(name: &str, path: &str, public: bool) -> NetApp {
        let conn = NetConn { addr: "1.2.3.4".into(), host: None, port: 443, proto: "tcp".into(), public, rx_bps: 0.0, tx_bps: 0.0, rx_total: 10, tx_total: 10 };
        NetApp { name: name.into(), path: Some(path.into()), conns: vec![conn], ..Default::default() }
    }

    #[test]
    fn learns_first_then_reports_each_program_once() {
        let mut n = NewApps { windows: "C:\\Windows".into(), ..Default::default() };
        let t = 1_800_000_000_000;
        assert_eq!(n.view(t).learning_until, Some(0));
        assert!(!n.feed(&[app("chrome.exe", "C:\\a\\chrome.exe", true)], t));
        assert_eq!(n.view(t).learning_until, Some(t + LEARN_MS));
        let later = t + LEARN_MS + 1;
        assert_eq!(n.view(later).learning_until, None);
        // Known (also from another folder), local-only and Windows' own programs are not news.
        assert!(!n.feed(&[app("Chrome.exe", "C:\\b\\Chrome.exe", true), app("nas.exe", "C:\\nas.exe", false), app("svchost.exe", "C:\\Windows\\System32\\svchost.exe", true)], later));
        assert!(n.feed(&[app("new.exe", "C:\\new.exe", true)], later));
        assert!(!n.feed(&[app("new.exe", "C:\\new.exe", true)], later));
        assert!(n.take_notice().unwrap().contains("new.exe"));
        assert_eq!(n.take_notice(), None);
        assert_eq!(n.view(later).apps.len(), 1);
        n.dismiss(Some("new.exe"));
        assert!(n.view(later).apps.is_empty());
        assert!(!n.feed(&[app("new.exe", "C:\\new.exe", true)], later));
    }
}
