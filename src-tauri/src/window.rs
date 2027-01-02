//! The main window. While the app sits in the tray its window is really closed, which ends the
//! WebView2 processes that take most of the memory. Everything else runs without it, and it is
//! made again when it is asked for.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, Window};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, FindWindowExW, GetWindowPlacement, GetWindowThreadProcessId, SetWindowPlacement, MSGFLT_ALLOW, SW_HIDE, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED,
    WINDOWPLACEMENT, WM_COPYDATA, WPF_RESTORETOMAXIMIZED,
};

use crate::util::wide;

pub const LABEL: &str = "main";
const FAILED: &str = "Pencere açılamadı; nedeni hata kaydında";

/// How long a closed window is only hidden: it comes back at once, and saves what was just typed.
const GRACE: Duration = Duration::from_secs(10);

#[derive(Default, Debug, PartialEq)]
enum Phase {
    #[default]
    Gone,
    Opening,
    Open,
    /// On its way out; `again`: asked for meanwhile.
    Closing { again: bool },
}

/// What to do when the window is asked for.
#[derive(Debug, PartialEq)]
enum Step {
    Show,
    Build,
    /// It comes by itself.
    Wait,
}

#[derive(Default)]
struct Life {
    phase: Phase,
    hidden: Option<Instant>,
}

impl Life {
    fn wanted(&mut self) -> Step {
        self.hidden = None;
        match &mut self.phase {
            Phase::Gone => {
                self.phase = Phase::Opening;
                Step::Build
            }
            Phase::Opening => Step::Wait,
            Phase::Open => Step::Show,
            Phase::Closing { again } => {
                *again = true;
                Step::Wait
            }
        }
    }

    fn built(&mut self, ok: bool) {
        self.phase = if ok { Phase::Open } else { Phase::Gone };
    }

    fn hide(&mut self, now: Instant) {
        self.hidden = Some(now);
    }

    /// Whether to close the window now. `busy`: it still has something to do.
    fn expired(&mut self, now: Instant, busy: bool) -> bool {
        let old = self.hidden.is_some_and(|since| now.saturating_duration_since(since) >= GRACE);
        let close = self.phase == Phase::Open && old && !busy;
        if close {
            self.phase = Phase::Closing { again: false };
            self.hidden = None;
        }
        close
    }

    /// The window is closed; whether to open it again.
    fn gone(&mut self) -> bool {
        std::mem::take(&mut self.phase) == Phase::Closing { again: true }
    }
}

/// Where the window was when it was closed.
#[derive(Clone, Copy)]
struct Place {
    normal: RECT,
    maximized: bool,
}

/// The lock is never held while Tauri is called: a thread that waits for the main one with it
/// would stop both.
#[derive(Default)]
pub struct Main {
    life: Mutex<Life>,
    place: Mutex<Option<Place>>,
}

impl Main {
    fn life<T>(&self, f: impl FnOnce(&mut Life) -> T) -> T {
        f(&mut self.life.lock().unwrap())
    }
}

/// Brings the window to the front; makes it first when there is none.
pub fn show(app: &AppHandle) {
    match app.state::<Main>().life(|l| l.wanted()) {
        Step::Show => {
            if let Some(w) = app.get_webview_window(LABEL) {
                raise(&w);
            }
        }
        Step::Build => {
            // WebView2 needs the main thread free while it starts.
            let app = app.clone();
            std::thread::spawn(move || build(&app));
        }
        Step::Wait => {}
    }
}

/// Lets a second copy of the app ask for the window when this one runs as administrator and that
/// one does not: Windows holds back messages to a program with more rights. This opens one message
/// of the single-instance plugin's hidden window. Any program can send it then, so all it may do is
/// show the window; what comes with it must stay unused.
pub fn hear_other_copies(identifier: &str) -> bool {
    own_window(&format!("{identifier}-sic"), &format!("{identifier}-siw")).is_some_and(let_through)
}

/// A window of this process; another program could have taken the same names.
fn own_window(class: &str, title: &str) -> Option<HWND> {
    let (class, title) = (wide(class), wide(title));
    let mut h: HWND = std::ptr::null_mut();
    loop {
        h = unsafe { FindWindowExW(std::ptr::null_mut(), h, class.as_ptr(), title.as_ptr()) };
        if h.is_null() {
            return None;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid == std::process::id() {
            return Some(h);
        }
    }
}

fn let_through(h: HWND) -> bool {
    unsafe { ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, std::ptr::null_mut()) != 0 }
}

fn raise(w: &WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

fn build(app: &AppHandle) {
    let config = app.config().app.windows.iter().find(|w| w.label == LABEL).expect("the main window is in tauri.conf.json");
    let made = WebviewWindowBuilder::from_config(app, config).and_then(|b| b.build()).and_then(|w| w.is_visible().map(|_| w));
    let main = app.state::<Main>();
    main.life(|l| l.built(made.is_ok()));
    match made {
        Ok(w) => {
            let place = *main.place.lock().unwrap();
            if let Some(place) = place {
                put(&w, place);
            }
            raise(&w);
        }
        Err(e) => {
            crate::errlog::error(format!("pencere: {e}"));
            crate::tell(app, Err(FAILED.into()));
        }
    }
}

/// The window's close button, with the app going on in the tray.
pub fn hide(w: &Window) {
    let main = w.state::<Main>();
    // A full screen is not a place to come back to.
    if !w.is_fullscreen().unwrap_or(false) {
        if let Some(place) = w.hwnd().ok().and_then(|h| place_of(h.0 as HWND)) {
            *main.place.lock().unwrap() = Some(place);
        }
    }
    let _ = w.hide();
    main.life(|l| l.hide(Instant::now()));
}

/// Called every second: closes the window for real once it has been hidden for a while.
pub fn tidy(app: &AppHandle, busy: bool) {
    let main = app.state::<Main>();
    if !main.life(|l| l.expired(Instant::now(), busy)) {
        return;
    }
    if !app.get_webview_window(LABEL).is_some_and(|w| w.destroy().is_ok()) {
        gone(app);
    }
}

/// The window has been closed.
pub fn gone(app: &AppHandle) {
    if app.state::<Main>().life(|l| l.gone()) {
        show(app);
    }
}

fn place_of(window: HWND) -> Option<Place> {
    unsafe {
        let mut p: WINDOWPLACEMENT = std::mem::zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(window, &mut p) == 0 {
            return None;
        }
        let state = p.showCmd as i32;
        let maximized = state == SW_SHOWMAXIMIZED || (state == SW_SHOWMINIMIZED && p.flags & WPF_RESTORETOMAXIMIZED != 0);
        Some(Place { normal: p.rcNormalPosition, maximized })
    }
}

/// Windows itself moves it back into view when that monitor is gone.
fn put(w: &WebviewWindow, place: Place) {
    let Ok(h) = w.hwnd() else { return };
    unsafe {
        let mut p: WINDOWPLACEMENT = std::mem::zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as u32;
        p.showCmd = SW_HIDE as u32;
        p.rcNormalPosition = place.normal;
        // Going to a monitor with another scale changes the size; the second time it is there already.
        SetWindowPlacement(h.0 as HWND, &p);
        SetWindowPlacement(h.0 as HWND, &p);
    }
    if place.maximized {
        let _ = w.maximize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_waiting_window_is_opened_to_other_copies() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow};
        let id = format!("pcm-test-{}", std::process::id());
        assert!(!hear_other_copies(&id), "there is no such window");
        // "Static" is a class every program has; the plugin's own class differs only in its name.
        let (class, title) = (wide("Static"), wide(&format!("{id}-siw")));
        let h = unsafe { CreateWindowExW(0, class.as_ptr(), title.as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null()) };
        assert_eq!(own_window("Static", &format!("{id}-siw")), Some(h));
        assert!(let_through(h));
        unsafe { DestroyWindow(h) };
        assert_eq!(own_window("Static", &format!("{id}-siw")), None);
        // Every desktop has this one, and it belongs to Explorer.
        assert_eq!(own_window("Shell_TrayWnd", ""), None);
    }

    fn open() -> Life {
        let mut l = Life::default();
        l.wanted();
        l.built(true);
        l
    }

    #[test]
    fn the_window_is_made_once_and_then_only_shown() {
        let mut l = Life::default();
        assert_eq!(l.wanted(), Step::Build);
        assert_eq!(l.wanted(), Step::Wait, "a second click while it is being made");
        l.built(true);
        assert_eq!(l.wanted(), Step::Show);
        let mut l = Life::default();
        l.wanted();
        l.built(false);
        assert_eq!(l.wanted(), Step::Build, "it failed; the next click tries again");
    }

    #[test]
    fn a_hidden_window_is_closed_after_a_while() {
        let t = Instant::now();
        let mut l = open();
        assert!(!l.expired(t + GRACE * 9, false), "it is on the screen");
        l.hide(t);
        assert!(!l.expired(t + GRACE / 2, false));
        assert!(!l.expired(t + GRACE, true), "an update is being downloaded");
        assert!(l.expired(t + GRACE, false));
        assert!(!l.expired(t + GRACE * 2, false), "only once");
        assert!(!l.gone());
        assert_eq!(l.wanted(), Step::Build);
    }

    #[test]
    fn a_window_that_came_back_stays() {
        let t = Instant::now();
        let mut l = open();
        l.hide(t);
        assert_eq!(l.wanted(), Step::Show);
        assert!(!l.expired(t + GRACE * 9, false));
    }

    #[test]
    fn a_window_asked_for_while_it_closes_comes_back() {
        let t = Instant::now();
        let mut l = open();
        l.hide(t);
        assert!(l.expired(t + GRACE, false));
        assert_eq!(l.wanted(), Step::Wait);
        assert!(l.gone());
        assert_eq!(l.wanted(), Step::Build);
    }
}
