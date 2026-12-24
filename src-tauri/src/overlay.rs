//! On-screen display: a transparent, always-on-top, click-through window that hugs its
//! content. Nothing is injected into the game, so it cannot crash it or trip anti-cheat;
//! the trade-off is that it only shows over borderless / windowed-fullscreen games.

use crate::state::AppState;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW};

const LABEL: &str = "overlay";
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TRANSPARENT: isize = 0x20;
const WS_EX_TOOLWINDOW: isize = 0x80;
const WS_EX_NOACTIVATE: isize = 0x0800_0000;

fn create(app: &AppHandle) -> Result<WebviewWindow, String> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#/overlay".into()))
        .title("PC Monitor OSD")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .inner_size(320.0, 200.0)
        .build()
        .map_err(|e| e.to_string())?;
    harden(&window);
    Ok(window)
}

/// Click-through, never focusable, out of Alt+Tab. Re-applied after every show because
/// the windowing layer rewrites the extended style when visibility changes.
fn harden(window: &WebviewWindow) {
    let _ = window.set_ignore_cursor_events(true);
    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            let h = hwnd.0 as _;
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let want = ex | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT;
            if want != ex {
                SetWindowLongPtrW(h, GWL_EXSTYLE, want);
            }
        }
    }
}

/// A hidden window holds on to its memory, so it is closed when it stays hidden.
const GRACE: Duration = Duration::from_secs(60);

/// Since when the window is there for nothing.
struct Idle(Option<Instant>);

impl Idle {
    /// Whether to close the hidden window now.
    fn close(&mut self, wanted: bool, now: Instant) -> bool {
        if wanted {
            self.0 = None;
            return false;
        }
        let close = now.saturating_duration_since(*self.0.get_or_insert(now)) >= GRACE;
        if close {
            self.0 = None;
        }
        close
    }
}

/// The telemetry thread and settings saves both call `sync`; creating the window twice
/// would leave an orphan behind.
static SYNC: Mutex<Idle> = Mutex::new(Idle(None));

/// Sizes the window to the reported content and anchors it to the configured corner.
pub fn place(app: &AppHandle, state: &AppState) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let cfg = state.settings.lock().unwrap().overlay.clone();
    let (w, h) = *state.overlay_size.lock().unwrap();
    let monitors = window.available_monitors().unwrap_or_default();
    let monitor = monitors
        .get(cfg.monitor)
        .cloned()
        .or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| monitors.first().cloned());
    let Some(monitor) = monitor else { return };
    let sf = monitor.scale_factor();
    let (mx, my) = (monitor.position().x as f64, monitor.position().y as f64);
    let (mw, mh) = (monitor.size().width as f64, monitor.size().height as f64);
    let (pw, ph) = (w * sf, h * sf);
    let (ox, oy) = (cfg.offset_x.max(0.0) * sf, cfg.offset_y.max(0.0) * sf);
    let pos = cfg.position.to_lowercase();
    let x = if pos.contains("left") {
        mx + ox
    } else if pos.contains("right") {
        mx + mw - pw - ox
    } else {
        mx + (mw - pw) / 2.0
    };
    let y = if pos.starts_with("bottom") { my + mh - ph - oy } else { my + oy };
    let _ = window.set_size(LogicalSize::new(w, h));
    let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

/// Shows / hides the OSD according to the settings and what is running. Cheap enough to
/// call every telemetry tick.
pub fn sync(app: &AppHandle, state: &AppState, in_game: bool, tick: u64) {
    let mut idle = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let cfg = state.settings.lock().unwrap().overlay.clone();
    // Nothing to draw (every item switched off) counts as hidden.
    let want = cfg.enabled && cfg.items.iter().any(|i| i.enabled) && (!cfg.only_in_game || in_game);
    let existing = app.get_webview_window(LABEL);
    let close = idle.close(want || existing.is_none(), Instant::now());
    if !want {
        if let Some(w) = existing {
            if close {
                let _ = w.destroy();
            } else if w.is_visible().unwrap_or(false) {
                let _ = w.hide();
            }
        }
        return;
    }
    let window = match existing {
        Some(w) => w,
        None => match create(app) {
            Ok(w) => w,
            Err(e) => {
                crate::errlog::error(format!("OSD penceresi açılamadı: {e}"));
                return;
            }
        },
    };
    if !window.is_visible().unwrap_or(false) {
        place(app, state);
        let _ = window.show();
        let _ = window.set_always_on_top(true);
        harden(&window);
    } else if tick % 5 == 0 {
        // A game grabbing the foreground can push other topmost windows above us.
        let _ = window.set_always_on_top(true);
        harden(&window);
    }
}

/// Content size reported by the OSD page (CSS px).
pub fn resize(app: &AppHandle, state: &AppState, width: f64, height: f64) {
    if !(width.is_finite() && height.is_finite()) {
        return;
    }
    let size = (width.clamp(40.0, 4000.0), height.clamp(16.0, 3000.0));
    *state.overlay_size.lock().unwrap() = size;
    place(app, state);
}

// ---------- Exclusive fullscreen warning ----------

pub const FULLSCREEN_TITLE: &str = "PC Monitor — gösterge görünmüyor";

/// The game whose exclusive fullscreen hides the OSD right now, for the strip in the window.
static BLOCKED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn blocked() -> Option<String> {
    BLOCKED.lock().unwrap().clone()
}

pub fn dismiss_blocked() {
    *BLOCKED.lock().unwrap() = None;
}

/// True while a Direct3D game owns the screen exclusively: no other window can show over it.
pub fn exclusive_fullscreen() -> bool {
    use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    let mut s = 0;
    unsafe { SHQueryUserNotificationState(&mut s) == 0 && s == QUNS_RUNNING_D3D_FULL_SCREEN }
}

pub fn fullscreen_body(game: &str) -> String {
    if crate::i18n::en() {
        format!("{game} runs in exclusive fullscreen, so the in-game overlay can't show over it. Choose Borderless in the game's video settings.")
    } else {
        format!("{game} tam ekran modunda çalıştığı için oyun içi gösterge üzerinde görünemiyor. Oyunun görüntü ayarlarından Çerçevesiz modu seçin.")
    }
}

/// Seconds in a row before the state counts; loading screens and alt-tab pass through it.
const HOLD_S: u32 = 5;

/// Notices a game hiding the OSD (pure; unit-tested). Fed once a second.
#[derive(Default)]
pub struct FullscreenWatch {
    exclusive_s: u32,
    windowed_s: u32,
    /// Games already warned about, until they are seen in borderless.
    told: std::collections::HashSet<String>,
    /// Notification waiting until Windows can show it.
    pending: Option<String>,
}

#[derive(Debug, PartialEq, Default)]
pub struct FullscreenNews {
    /// Some = the strip's new content (inner None: take it down).
    pub strip: Option<Option<String>>,
    /// Game to send the notification about.
    pub notify: Option<String>,
}

impl FullscreenWatch {
    /// `game` = (id, name) of the session's game while it is in front; `can_notify` = Windows
    /// would show a notification now (not muted for the game).
    pub fn feed(&mut self, osd_on: bool, game: Option<(&str, &str)>, exclusive: bool, can_notify: bool) -> FullscreenNews {
        let mut news = FullscreenNews::default();
        match game {
            Some((id, name)) if osd_on && exclusive => {
                self.windowed_s = 0;
                self.exclusive_s += 1;
                if self.exclusive_s == HOLD_S && self.told.insert(id.to_string()) {
                    self.pending = Some(name.to_string());
                    news.strip = Some(Some(name.to_string()));
                }
            }
            Some((id, _)) if !exclusive => {
                self.exclusive_s = 0;
                self.windowed_s += 1;
                // Switched to borderless: the advice was followed.
                if self.windowed_s == HOLD_S && self.told.remove(id) {
                    self.pending = None;
                    news.strip = Some(None);
                }
            }
            _ => {
                self.exclusive_s = 0;
                self.windowed_s = 0;
            }
        }
        // Over an exclusive game Windows holds notifications back, so it goes out after alt-tab or exit.
        if game.is_none() && !exclusive && can_notify {
            news.notify = self.pending.take();
        }
        news
    }
}

/// One telemetry tick of the watch: updates the strip and sends the notification.
pub fn watch_fullscreen(
    app: &AppHandle,
    state: &AppState,
    watch: &mut FullscreenWatch,
    game: Option<(&str, &str)>,
    in_front: bool,
    notify: &mut dyn FnMut(&str, String),
) {
    use tauri::Emitter;
    let osd_on = {
        let s = state.settings.lock().unwrap();
        s.overlay.enabled && s.overlay.items.iter().any(|i| i.enabled)
    };
    let news = watch.feed(osd_on, game.filter(|_| in_front), exclusive_fullscreen(), crate::toasts::get() != 0);
    if let Some(strip) = news.strip {
        *BLOCKED.lock().unwrap() = strip.clone();
        let _ = app.emit("osd-blocked", strip);
    }
    if let Some(name) = news.notify {
        notify(FULLSCREEN_TITLE, fullscreen_body(&name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_display_is_closed_a_while_after_the_game() {
        let t = Instant::now();
        let mut idle = Idle(None);
        assert!(!idle.close(true, t) && !idle.close(false, t));
        assert!(!idle.close(false, t + GRACE / 2));
        assert!(!idle.close(true, t + GRACE), "the next game has begun");
        assert!(!idle.close(false, t + GRACE + GRACE / 2));
        assert!(idle.close(false, t + GRACE * 3));
        assert!(!idle.close(false, t + GRACE * 3), "once");
    }

    #[test]
    fn exclusive_fullscreen_is_reported_once_and_cleared_by_borderless() {
        let mut w = FullscreenWatch::default();
        let g = Some(("g1", "Game"));
        let quiet = FullscreenNews::default();
        // A short pass through fullscreen says nothing.
        for _ in 0..HOLD_S - 1 {
            assert_eq!(w.feed(true, g, true, false), quiet);
        }
        assert_eq!(w.feed(true, None, false, true), quiet);
        // Held: the strip comes up at once, the notification waits for alt-tab and for unmuting.
        for _ in 0..HOLD_S - 1 {
            assert_eq!(w.feed(true, g, true, false), quiet);
        }
        assert_eq!(w.feed(true, g, true, false).strip, Some(Some("Game".into())));
        assert_eq!(w.feed(true, None, false, false), quiet, "still muted");
        assert_eq!(w.feed(true, None, false, true).notify.as_deref(), Some("Game"));
        // Not repeated for the same game.
        for _ in 0..20 {
            assert_eq!(w.feed(true, g, true, true), quiet);
        }
        // Borderless takes the strip down; going back to fullscreen warns again.
        let news: Vec<_> = (0..HOLD_S).map(|_| w.feed(true, g, false, true)).collect();
        assert_eq!(news.last().unwrap().strip, Some(None));
        let again: Vec<_> = (0..HOLD_S).map(|_| w.feed(true, g, true, true)).collect();
        assert_eq!(again.last().unwrap().strip, Some(Some("Game".into())));
        // With the OSD off there is nothing to warn about.
        let mut off = FullscreenWatch::default();
        for _ in 0..20 {
            assert_eq!(off.feed(false, g, true, true), quiet);
        }
    }
}
