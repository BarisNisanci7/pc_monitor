//! Monitor brightness over DDC/CI, the control channel in the video cable.
//!
//! A monitor takes some 60 ms to answer, sometimes seconds, so one thread of its own does all
//! the talking (`run`); the rest of the app leaves wishes and reads what is known. The monitor
//! remembers its brightness itself, so nothing is stored here. Screens without DDC/CI (built-in
//! laptop panels, monitors with it switched off) are left out.

use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Percent by monitor key.
pub type Levels = BTreeMap<String, u8>;

/// One connected monitor. Tests put a stand-in here, so they never touch a real one.
pub trait Panel {
    /// Stays the same as long as the monitor is on the same port.
    fn key(&self) -> &str;
    fn name(&self) -> &str;
    /// The current and the highest value; None = no answer.
    fn get(&self) -> Option<(u32, u32)>;
    fn set(&self, value: u32);
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub key: String,
    pub name: String,
    pub percent: u8,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub screens: Vec<Screen>,
    /// Screens whose brightness can't be controlled.
    pub others: usize,
    /// Names of the monitors that did not take the last change.
    pub failed: Vec<String>,
    /// A change is still on its way.
    pub busy: bool,
}

#[derive(Default)]
struct Inner {
    view: View,
    /// The highest value of each monitor.
    max: BTreeMap<String, u32>,
    /// Not sent yet.
    wishes: Levels,
    /// Sent, not read back yet.
    sent: Levels,
    reread: bool,
}

#[derive(Default)]
pub struct Brightness {
    inner: Mutex<Inner>,
    wake: Condvar,
}

/// Sending a value over and over would only keep the monitor busy, so it is read back once.
const SETTLE: Duration = Duration::from_millis(300);
/// A monitor may round to steps of its own; further off, it did not take the value.
const MISSED: u8 = 5;

impl Inner {
    fn due(&self) -> bool {
        self.reread || !self.wishes.is_empty()
    }
}

impl Brightness {
    /// What is known, with the wishes already in it: nobody should see the old value meanwhile.
    pub fn view(&self) -> View {
        let i = self.inner.lock().unwrap();
        let mut view = i.view.clone();
        view.busy = !(i.wishes.is_empty() && i.sent.is_empty());
        for s in &mut view.screens {
            if let Some(percent) = i.wishes.get(&s.key).or(i.sent.get(&s.key)) {
                s.percent = *percent;
            }
        }
        view
    }

    pub fn levels(&self) -> Levels {
        self.view().screens.into_iter().map(|s| (s.key, s.percent)).collect()
    }

    pub fn wish(&self, levels: &Levels) {
        self.inner.lock().unwrap().wishes.extend(levels.clone());
        self.wake.notify_one();
    }

    /// The monitor's own buttons change it too; asks for a fresh look.
    pub fn reread(&self) {
        self.inner.lock().unwrap().reread = true;
        self.wake.notify_one();
    }

    /// Does all the talking to the monitors, for as long as the app runs. `done` hears the
    /// outcome of every round.
    pub fn run(&self, open: impl Fn() -> Vec<Box<dyn Panel>>, done: impl Fn(&View)) {
        loop {
            drop(self.wake.wait_while(self.inner.lock().unwrap(), |i| !i.due()).unwrap());
            self.round(&open(), SETTLE);
            done(&self.view());
        }
    }

    #[cfg(test)]
    pub fn waiting(&self) -> Levels {
        self.inner.lock().unwrap().wishes.clone()
    }

    #[cfg(test)]
    fn due(&self) -> bool {
        self.inner.lock().unwrap().due()
    }

    /// Sends the wishes, then reads every monitor back once no new wish comes for `settle`.
    fn round(&self, panels: &[Box<dyn Panel>], settle: Duration) {
        let (wishes, highest) = {
            let mut i = self.inner.lock().unwrap();
            i.reread = false;
            i.view.failed.clear();
            let wishes = std::mem::take(&mut i.wishes);
            i.sent.extend(wishes.clone());
            (wishes, i.max.clone())
        };
        for p in panels {
            let Some(percent) = wishes.get(p.key()) else { continue };
            if let Some(max) = highest.get(p.key()).copied().or_else(|| p.get().map(|(_, max)| max)) {
                p.set((*percent as u32 * max + 50) / 100);
            }
        }
        if !wishes.is_empty() {
            let (i, _) = self.wake.wait_timeout_while(self.inner.lock().unwrap(), settle, |i| i.wishes.is_empty()).unwrap();
            if !i.wishes.is_empty() {
                return;
            }
        }

        let answers: Vec<_> = panels.iter().map(|p| p.get().filter(|(_, max)| *max > 0)).collect();
        let mut i = self.inner.lock().unwrap();
        let sent = std::mem::take(&mut i.sent);
        let mut view = View::default();
        for (p, answer) in panels.iter().zip(answers) {
            let key = p.key().to_string();
            let now = answer.map(|(now, max)| {
                i.max.insert(key.clone(), max);
                ((now.min(max) * 100 + max / 2) / max) as u8
            });
            // A wish that came while reading is looked at in its own round.
            let wanted = sent.get(&key).filter(|_| !i.wishes.contains_key(&key));
            if wanted.is_some_and(|w| now.is_none_or(|now| now.abs_diff(*w) > MISSED)) {
                view.failed.push(p.name().to_string());
            }
            let before = i.view.screens.iter().find(|s| s.key == key).map(|s| s.percent);
            match now.or(before) {
                Some(percent) => view.screens.push(Screen { key, name: p.name().to_string(), percent }),
                None => view.others += 1,
            }
        }
        i.view = view;
    }
}

/// "\\?\DISPLAY#GSM5CE2#5&25e7217f&0&UID4353#{…}" -> "GSM5CE2#5&25e7217f&0&UID4353".
pub fn key_of(device_path: &str) -> Option<String> {
    let (_, rest) = device_path.split_once("DISPLAY#")?;
    rest.split_once("#{").map(|(key, _)| key.to_string())
}

/// Two monitors of the same model would look alike in the list.
pub fn tell_apart(names: &mut [String]) {
    let all = names.to_vec();
    for (n, name) in names.iter_mut().enumerate() {
        if !name.is_empty() && all.iter().filter(|x| **x == all[n]).count() > 1 {
            *name = format!("{name} ({})", all[..=n].iter().filter(|x| **x == all[n]).count());
        }
    }
}

/// Steps offered in the tray menu, %.
pub const STEPS: [u8; 11] = [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100];

/// One list of steps in the tray menu: a monitor, or all of them (empty key).
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: String,
    pub label: String,
    /// None: the monitors differ.
    pub percent: Option<u8>,
}

impl Group {
    /// Marked in the menu; 1% off can be the monitor's rounding.
    pub fn is_at(&self, step: u8) -> bool {
        self.percent.is_some_and(|p| p.abs_diff(step) <= 1)
    }
}

pub fn groups(screens: &[Screen], en: bool) -> Vec<Group> {
    let group = |key: &str, name: &str, percent: Option<u8>| {
        // A menu takes a single "&" for a shortcut letter.
        let name = name.replace('&', "&&");
        let label = match (percent, en) {
            (None, _) => name,
            (Some(p), false) => format!("{name}: %{p}"),
            (Some(p), true) => format!("{name}: {p}%"),
        };
        Group { key: key.to_string(), label, percent }
    };
    match screens {
        [] => Vec::new(),
        [one] => vec![group(&one.key, if en { "Monitor brightness" } else { "Monitör parlaklığı" }, Some(one.percent))],
        [first, rest @ ..] => {
            let same = rest.iter().all(|s| s.percent == first.percent).then_some(first.percent);
            let all = group("", if en { "All monitors" } else { "Tüm monitörler" }, same);
            std::iter::once(all).chain(screens.iter().map(|s| group(&s.key, &s.name, Some(s.percent)))).collect()
        }
    }
}

/// Id of a step in the tray menu, and what a click on it asks for.
pub fn step_id(group: &Group, step: u8) -> String {
    format!("dim:{step}:{}", group.key)
}

pub fn step_wish(id: &str, screens: &[Screen]) -> Option<Levels> {
    let (step, key) = id.strip_prefix("dim:")?.split_once(':')?;
    let step = step.parse().ok().filter(|s| STEPS.contains(s))?;
    Some(screens.iter().filter(|s| key.is_empty() || s.key == key).map(|s| (s.key.clone(), step)).collect())
}

/// For a notification: no window may be open.
pub fn failed_message(names: &[String], en: bool) -> String {
    let names = names.join(", ");
    match en {
        false => format!("Parlaklık değiştirilemedi: {names}. Monitör HDR ya da otomatik parlaklık kipinde olabilir."),
        true => format!("Could not change the brightness: {names}. The monitor may be in HDR or automatic brightness mode."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    #[derive(Clone)]
    struct Fake {
        key: &'static str,
        now: Rc<Cell<u32>>,
        max: u32,
        answers: Rc<Cell<bool>>,
        /// Ignores changes, like a monitor in HDR mode.
        locked: bool,
        writes: Rc<RefCell<Vec<u32>>>,
        on_write: Option<Rc<dyn Fn()>>,
    }

    fn fake(key: &'static str, now: u32, max: u32) -> Fake {
        Fake { key, now: Rc::new(Cell::new(now)), max, answers: Rc::new(Cell::new(true)), locked: false, writes: Default::default(), on_write: None }
    }

    impl Panel for Fake {
        fn key(&self) -> &str {
            self.key
        }
        fn name(&self) -> &str {
            self.key
        }
        fn get(&self) -> Option<(u32, u32)> {
            self.answers.get().then(|| (self.now.get(), self.max))
        }
        fn set(&self, value: u32) {
            self.writes.borrow_mut().push(value);
            if !self.locked {
                self.now.set(value);
            }
            if let Some(f) = &self.on_write {
                f();
            }
        }
    }

    fn round(b: &Brightness, panels: &[&Fake]) {
        let panels: Vec<Box<dyn Panel>> = panels.iter().map(|p| Box::new((*p).clone()) as Box<dyn Panel>).collect();
        b.round(&panels, Duration::ZERO);
    }

    fn levels(l: &[(&str, u8)]) -> Levels {
        l.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn a_change_goes_to_its_monitor_only() {
        let (b, one, two) = (Brightness::default(), fake("one", 32, 100), fake("two", 34, 100));
        assert!(!b.due(), "nobody asked for anything");
        b.reread();
        assert!(b.due());
        round(&b, &[&one, &two]);
        assert_eq!(b.levels(), levels(&[("one", 32), ("two", 34)]));
        assert!(!b.due());

        b.wish(&levels(&[("two", 70)]));
        assert!(b.due());
        assert_eq!(b.levels(), levels(&[("one", 32), ("two", 70)]), "shown at once");
        round(&b, &[&one, &two]);
        assert!(one.writes.borrow().is_empty());
        assert_eq!(*two.writes.borrow(), [70]);
        assert_eq!(b.levels(), levels(&[("one", 32), ("two", 70)]));
        assert!(!b.due() && b.view().failed.is_empty());
    }

    #[test]
    fn while_dragging_only_the_last_value_is_sent() {
        let (b, one) = (Brightness::default(), fake("one", 32, 100));
        for v in [40, 50, 60] {
            b.wish(&levels(&[("one", v)]));
        }
        round(&b, &[&one]);
        assert_eq!(*one.writes.borrow(), [60]);
        // A profile that sets no brightness gives the thread nothing to do.
        b.wish(&Levels::new());
        assert!(!b.due());
    }

    #[test]
    fn a_value_wished_meanwhile_comes_next_without_a_false_alarm() {
        let b = Rc::new(Brightness::default());
        let mut one = fake("one", 32, 100);
        b.reread();
        round(&b, &[&one]);
        assert!(!b.view().busy);
        one.locked = true;
        let again = b.clone();
        one.on_write = Some(Rc::new(move || again.wish(&levels(&[("one", 90)]))));
        b.wish(&levels(&[("one", 60)]));
        round(&b, &[&one]);
        assert!(b.due());
        assert_eq!(b.levels(), levels(&[("one", 90)]), "the slider does not jump back");
        assert!(b.view().busy && b.view().failed.is_empty(), "not looked at yet");
        one.locked = false;
        one.on_write = None;
        round(&b, &[&one]);
        assert_eq!(*one.writes.borrow(), [60, 90]);
        assert!(!b.due() && b.view().failed.is_empty());
    }

    #[test]
    fn a_monitor_that_ignores_the_change_shows_its_real_value_and_is_named() {
        let (b, mut one, two) = (Brightness::default(), fake("one", 32, 100), fake("two", 34, 100));
        one.locked = true;
        b.wish(&levels(&[("one", 80), ("two", 80)]));
        round(&b, &[&one, &two]);
        assert_eq!(b.levels(), levels(&[("one", 32), ("two", 80)]));
        assert_eq!(b.view().failed, ["one"]);
        // Working again.
        one.locked = false;
        b.wish(&levels(&[("one", 80)]));
        round(&b, &[&one, &two]);
        assert!(b.view().failed.is_empty());
    }

    #[test]
    fn percent_is_of_the_monitors_own_highest_value() {
        let (b, one) = (Brightness::default(), fake("one", 10, 50));
        b.reread();
        round(&b, &[&one]);
        assert_eq!(b.levels(), levels(&[("one", 20)]));
        b.wish(&levels(&[("one", 100)]));
        round(&b, &[&one]);
        assert_eq!(*one.writes.borrow(), [50]);
        // Steps of the monitor's own are no failure.
        b.wish(&levels(&[("one", 33)]));
        round(&b, &[&one]);
        assert_eq!(b.levels(), levels(&[("one", 34)]));
        assert!(b.view().failed.is_empty());
    }

    #[test]
    fn a_silent_screen_is_left_out_unless_it_answered_before() {
        let (b, one, two) = (Brightness::default(), fake("one", 32, 100), fake("two", 34, 0));
        let never = fake("never", 1, 100);
        never.answers.set(false);
        b.reread();
        round(&b, &[&one, &two, &never]);
        assert_eq!(b.levels(), levels(&[("one", 32)]));
        assert_eq!(b.view().others, 2);
        // DDC/CI answers get lost now and then.
        one.answers.set(false);
        b.reread();
        round(&b, &[&one]);
        assert_eq!(b.levels(), levels(&[("one", 32)]));
        assert_eq!(b.view().others, 0);
        // But whether a change arrived is then unknown.
        b.wish(&levels(&[("one", 70)]));
        round(&b, &[&one]);
        assert_eq!(b.view().failed, ["one"]);
        assert_eq!(b.levels(), levels(&[("one", 32)]));
        // Unplugged: gone from the list, and a profile that knows it does not fail.
        b.wish(&levels(&[("one", 70)]));
        round(&b, &[]);
        assert_eq!(b.view(), View::default());
        assert!(!b.due());
    }

    #[test]
    fn monitors_are_known_by_their_port_and_told_apart_by_name() {
        assert_eq!(key_of(r"\\?\DISPLAY#GSM5CE2#5&25e7217f&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}").as_deref(), Some("GSM5CE2#5&25e7217f&0&UID4353"));
        assert_eq!(key_of(""), None);
        assert_eq!(key_of(r"\\?\DISPLAY#GSM5CE2"), None);
        let mut names = ["LG", "Dell", "LG", "LG"].map(String::from);
        tell_apart(&mut names);
        assert_eq!(names, ["LG (1)", "Dell", "LG (2)", "LG (3)"]);
        // Without a name there is nothing to number.
        let mut names = [String::new(), String::new()];
        tell_apart(&mut names);
        assert_eq!(names, ["", ""]);
    }

    fn screens(l: &[(&str, &str, u8)]) -> Vec<Screen> {
        l.iter().map(|(key, name, percent)| Screen { key: key.to_string(), name: name.to_string(), percent: *percent }).collect()
    }

    #[test]
    fn the_tray_menu_offers_each_monitor_and_all_together() {
        let labels = |s: &[Screen], en| groups(s, en).into_iter().map(|g| (g.key, g.label, g.percent)).collect::<Vec<_>>();
        let s = |k: &str, l: &str, p| (k.to_string(), l.to_string(), p);
        assert!(groups(&[], false).is_empty(), "nothing to offer");
        // A single monitor needs no name and no "all".
        assert_eq!(labels(&screens(&[("a#1", "LG", 32)]), false), [s("a#1", "Monitör parlaklığı: %32", Some(32))]);
        let two = screens(&[("a#1", "LG", 32), ("b#1", "B&O", 34)]);
        assert_eq!(labels(&two, false), [s("", "Tüm monitörler", None), s("a#1", "LG: %32", Some(32)), s("b#1", "B&&O: %34", Some(34))]);
        assert_eq!(labels(&two, true)[..2], [s("", "All monitors", None), s("a#1", "LG: 32%", Some(32))]);
        assert_eq!(labels(&screens(&[("a", "A", 50), ("b", "B", 50)]), true)[0], s("", "All monitors: 50%", Some(50)));
    }

    #[test]
    fn a_step_in_the_tray_menu_changes_its_monitor_or_all() {
        let two = screens(&[("GSM#5&2:5", "LG", 32), ("b", "B", 70)]);
        let g = groups(&two, false);
        assert_eq!(step_wish(&step_id(&g[1], 40), &two), Some(levels(&[("GSM#5&2:5", 40)])));
        assert_eq!(step_wish(&step_id(&g[0], 100), &two), Some(levels(&[("GSM#5&2:5", 100), ("b", 100)])));
        assert_eq!(step_wish("fan:silent", &two), None);
        assert_eq!(step_wish("dim:300:b", &two), None);
        // The mark: only where the monitor really is.
        assert!(STEPS.iter().all(|step| !g[0].is_at(*step) && !g[1].is_at(*step)));
        assert_eq!(STEPS.iter().filter(|step| g[2].is_at(**step)).collect::<Vec<_>>(), [&70]);
    }

    #[test]
    fn the_message_names_the_monitors() {
        let names = ["LG ULTRAGEAR".to_string(), "Dell".to_string()];
        assert!(failed_message(&names, false).contains("LG ULTRAGEAR, Dell"));
        assert!(failed_message(&names, true).contains("LG ULTRAGEAR, Dell"));
        assert_ne!(failed_message(&names, false), failed_message(&names, true));
    }
}
