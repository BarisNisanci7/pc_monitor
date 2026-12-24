//! Hardware errors that Windows wrote to the event log (WHEA): from the processor, the memory
//! or a PCIe device. The corrected ones pass unnoticed and are often the first sign of an
//! unstable overclock or a badly seated card.

use crate::util::{from_wide, load_json, save_json, wide};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::EventLog::{EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection, EvtRender, EvtRenderEventXml};

const DAY: u64 = 86_400_000;
/// How far back the hardware page looks.
pub const SHOWN_MS: u64 = 30 * DAY;
/// A loose card can write hundreds a minute.
const MOST: usize = 2000;
pub const TITLE: &str = "PC Monitor — donanım hatası";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Cpu,
    Memory,
    Pcie,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub t: u64,
    pub part: Part,
    /// Not corrected: Windows had to stop, or data was lost.
    pub fatal: bool,
}

/// Errors of one sort.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Kind {
    pub part: Part,
    pub fatal: bool,
    pub count: u32,
    pub last: u64,
}

/// What an event id stands for, after the provider's own list; None = not an error.
fn meaning(id: u32) -> Option<(Part, bool)> {
    Some(match id {
        1 => (Part::Other, true),
        2 => (Part::Other, false),
        18 | 20 | 29 => (Part::Cpu, true),
        19 | 21 | 28 => (Part::Cpu, false),
        22 | 46 | 48 => (Part::Memory, true),
        23 | 47 | 49 => (Part::Memory, false),
        16 | 24 | 26 | 40 | 42 | 44 => (Part::Pcie, true),
        17 | 25 | 27 | 41 | 43 | 45 => (Part::Pcie, false),
        _ => return None,
    })
}

/// "2026-12-24T10:21:40.1234567Z" -> ms since 1970.
fn time_ms(iso: &str) -> Option<u64> {
    let n = |from: usize, to: usize| iso.get(from..to)?.parse::<u64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (hour, min, sec) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if y < 1970 || !(1..=12).contains(&m) {
        return None;
    }
    // Days since 1970-01-01 (H. Hinnant), counting years from March.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    let ms = iso.get(20..23).and_then(|f| f.parse::<u64>().ok()).unwrap_or(0);
    Some((((days * 24 + hour) * 60 + min) * 60 + sec) * 1000 + ms)
}

fn parse(xml: &str) -> Option<Event> {
    let id = xml.split_once("<EventID")?.1.split_once('>')?.1.split_once('<')?.0.parse().ok()?;
    let at = xml.split_once("SystemTime=")?.1.get(1..)?.split(['\'', '"']).next()?;
    let (part, fatal) = meaning(id)?;
    Some(Event { t: time_ms(at)?, part, fatal })
}

/// The worst first, then the latest.
pub fn kinds(events: &[Event]) -> Vec<Kind> {
    let mut out: Vec<Kind> = Vec::new();
    for e in events {
        match out.iter_mut().find(|k| (k.part, k.fatal) == (e.part, e.fatal)) {
            Some(k) => {
                k.count += 1;
                k.last = k.last.max(e.t);
            }
            None => out.push(Kind { part: e.part, fatal: e.fatal, count: 1, last: e.t }),
        }
    }
    out.sort_by_key(|k| (!k.fatal, std::cmp::Reverse(k.last)));
    out
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Store {
    /// Everything up to here was looked at.
    seen: u64,
    /// When each part was last reported.
    told: BTreeMap<Part, u64>,
}

/// Remembers over restarts: an error that brings Windows down is written at the next start.
#[derive(Default)]
pub struct Watch {
    store: Store,
    path: Option<PathBuf>,
}

impl Watch {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("whea.json");
        Self { store: load_json(&path).unwrap_or_default(), path: Some(path) }
    }

    /// Errors since the last look; what of them to report.
    pub fn look(&mut self, now: u64) -> Vec<Kind> {
        // The very first look only finds out where to start.
        let since = if self.store.seen == 0 { now } else { self.store.seen };
        let Some(events) = read(since) else { return Vec::new() };
        let before = self.store.clone();
        let news = self.feed(&events, now);
        if let (true, Some(path)) = (before != self.store, &self.path) {
            if let Err(e) = save_json(path, &self.store) {
                crate::errlog::error(format!("donanım hatası kaydı: {e}"));
            }
        }
        news
    }

    fn feed(&mut self, events: &[Event], now: u64) -> Vec<Kind> {
        if self.store.seen == 0 {
            self.store.seen = now;
        }
        let new: Vec<Event> = events.iter().filter(|e| e.t > self.store.seen).cloned().collect();
        self.store.seen = new.iter().map(|e| e.t).fold(self.store.seen, u64::max);
        let mut news = kinds(&new);
        news.retain(|k| k.fatal || self.store.told.get(&k.part).is_none_or(|t| now.saturating_sub(*t) >= DAY));
        for k in &news {
            self.store.told.insert(k.part, now);
        }
        news
    }
}

/// For the notification.
pub fn body(news: &[Kind], en: bool) -> String {
    let mut out: Vec<String> = news
        .iter()
        .map(|k| {
            let part = match (k.part, en) {
                (Part::Cpu, false) => "işlemci",
                (Part::Memory, false) => "bellek",
                (Part::Pcie, false) => "PCIe bağlantısı",
                (Part::Other, false) => "bilinmeyen parça",
                (Part::Cpu, true) => "processor",
                (Part::Memory, true) => "memory",
                (Part::Pcie, true) => "PCIe link",
                (Part::Other, true) => "unknown part",
            };
            match (k.fatal, en) {
                (true, false) => format!("Ciddi hata: {part}."),
                (false, false) => format!("Düzeltilen hata: {part} ({} kez).", k.count),
                (true, true) => format!("Fatal error: {part}."),
                (false, true) => format!("Error that was corrected: {part} ({} times).", k.count),
            }
        })
        .collect();
    out.push(if en { "Details are on the Hardware page." } else { "Ayrıntısı Donanım sayfasında." }.to_string());
    out.join(" ")
}

/// Hardware errors after `since`, newest first; None = the log could not be read.
pub fn read(since: u64) -> Option<Vec<Event>> {
    // The age is what the log can compare with; one second more, the rest is sorted out below.
    let age = crate::util::now_ms().saturating_sub(since) + 1000;
    let query = format!("*[System[Provider[@Name='Microsoft-Windows-WHEA-Logger'] and TimeCreated[timediff(@SystemTime) <= {age}]]]");
    let mut out = Vec::new();
    unsafe {
        let found = EvtQuery(0, wide("System").as_ptr(), wide(&query).as_ptr(), EvtQueryChannelPath | EvtQueryReverseDirection);
        if found == 0 {
            return None;
        }
        let mut batch = [0isize; 32];
        let mut count = 0;
        while out.len() < MOST && EvtNext(found, batch.len() as u32, batch.as_mut_ptr(), 2000, 0, &mut count) != 0 {
            for event in &batch[..count as usize] {
                let (mut used, mut properties) = (0, 0);
                let mut buf = vec![0u16; 8192];
                let mut render = |buf: &mut Vec<u16>| EvtRender(0, *event, EvtRenderEventXml, (buf.len() * 2) as u32, buf.as_mut_ptr() as *mut _, &mut used, &mut properties) != 0;
                let ok = render(&mut buf) || {
                    buf.resize(65536, 0);
                    render(&mut buf)
                };
                if ok {
                    out.extend(parse(&from_wide(&buf)).filter(|e| e.t > since));
                }
                EvtClose(*event);
            }
        }
        EvtClose(found);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_798_000_000_000;

    fn event(t: u64, part: Part, fatal: bool) -> Event {
        Event { t, part, fatal }
    }

    #[test]
    fn events_are_read_from_their_xml() {
        let xml = |id: u32, at: &str| {
            format!("<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='Microsoft-Windows-WHEA-Logger' Guid='{{c26c4f3c-3f66-4e99-8f8a-39405cfed220}}'/><EventID>{id}</EventID><Version>1</Version><Level>3</Level><TimeCreated SystemTime='{at}'/><EventRecordID>77</EventRecordID></System><EventData><Data Name='ErrorSource'>4</Data></EventData></Event>")
        };
        assert_eq!(parse(&xml(17, "1970-01-02T00:00:01.5000000Z")), Some(event(DAY + 1500, Part::Pcie, false)));
        assert_eq!(parse(&xml(18, "2024-02-29T12:00:00Z")), Some(event(1_709_208_000_000, Part::Cpu, true)));
        assert_eq!(parse(&xml(3, "2024-02-29T12:00:00Z")), None, "only information");
        assert_eq!(parse(&xml(17, "yesterday")), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn ids_mean_what_the_provider_says() {
        assert_eq!(meaning(19), Some((Part::Cpu, false)));
        assert_eq!(meaning(20), Some((Part::Cpu, true)));
        // Fatal, though Windows files it as a warning.
        assert_eq!(meaning(29), Some((Part::Cpu, true)));
        assert_eq!(meaning(47), Some((Part::Memory, false)));
        assert_eq!(meaning(48), Some((Part::Memory, true)));
        assert_eq!(meaning(16), Some((Part::Pcie, true)));
        assert_eq!(meaning(41), Some((Part::Pcie, false)));
        assert_eq!((meaning(1), meaning(2)), (Some((Part::Other, true)), Some((Part::Other, false))));
        assert_eq!((meaning(3), meaning(999)), (None, None));
    }

    #[test]
    fn errors_are_counted_by_sort_with_the_worst_first() {
        let list = [event(9, Part::Pcie, false), event(7, Part::Cpu, false), event(5, Part::Pcie, false), event(1, Part::Memory, true)];
        let k = |part, fatal, count, last| Kind { part, fatal, count, last };
        assert_eq!(kinds(&list), [k(Part::Memory, true, 1, 1), k(Part::Pcie, false, 2, 9), k(Part::Cpu, false, 1, 7)]);
        assert!(kinds(&[]).is_empty());
    }

    #[test]
    fn each_error_is_reported_once_and_a_flood_once_a_day() {
        let mut w = Watch::default();
        assert!(w.feed(&[], T0).is_empty());
        assert_eq!(w.store.seen, T0, "history from before the app is not news");
        let news = w.feed(&[event(T0 + 5000, Part::Pcie, false), event(T0 + 4000, Part::Pcie, false)], T0 + 60_000);
        assert_eq!(news, [Kind { part: Part::Pcie, fatal: false, count: 2, last: T0 + 5000 }]);
        // The same ones again, then new ones of the same part, then another part.
        assert!(w.feed(&[event(T0 + 5000, Part::Pcie, false)], T0 + 120_000).is_empty());
        assert!(w.feed(&[event(T0 + 130_000, Part::Pcie, false)], T0 + 180_000).is_empty(), "told today");
        assert_eq!(w.feed(&[event(T0 + 190_000, Part::Memory, false)], T0 + 240_000).len(), 1);
        // What Windows could not correct is always worth a word.
        assert_eq!(w.feed(&[event(T0 + 250_000, Part::Pcie, true)], T0 + 300_000).len(), 1);
        assert_eq!(w.feed(&[event(T0 + 2 * DAY, Part::Pcie, false)], T0 + 2 * DAY + 1).len(), 1, "a new day");
    }

    #[test]
    fn an_error_written_while_the_app_was_closed_is_reported_at_the_next_start() {
        let dir = std::env::temp_dir().join(format!("pcm-whea-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut w = Watch::load(&dir);
        assert!(w.look(crate::util::now_ms()).is_empty());
        let mut next = Watch::load(&dir);
        assert!(next.store.seen > 0 && next.store == w.store);
        let t = next.store.seen;
        assert_eq!(next.feed(&[event(t + 1, Part::Cpu, true)], t + DAY).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_notification_says_what_and_how_bad() {
        let k = |part, fatal, count| Kind { part, fatal, count, last: 1 };
        let tr = body(&[k(Part::Cpu, true, 1), k(Part::Pcie, false, 12)], false);
        assert!(tr.contains("işlemci") && tr.contains("PCIe") && tr.contains("12"), "{tr}");
        let en = body(&[k(Part::Memory, false, 3)], true);
        assert!(en.contains("memory") && en.contains("corrected") && en.contains('3'), "{en}");
    }

    /// cargo test whea:: -- --ignored --nocapture
    #[test]
    #[ignore = "reads this computer"]
    fn the_log_of_this_computer() {
        let started = std::time::Instant::now();
        println!("{:?} in {} ms", read(0).map(|e| kinds(&e)), started.elapsed().as_millis());
    }
}
