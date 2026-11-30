//! On-screen display: a transparent, always-on-top, click-through window that hugs its
//! content. Nothing is injected into the game, so it cannot crash it or trip anti-cheat;
//! the trade-off is that it only shows over borderless / windowed-fullscreen games.

use crate::state::AppState;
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

/// The telemetry thread and settings saves both call `sync`; creating the window twice
/// would leave an orphan behind.
static SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    let _guard = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let cfg = state.settings.lock().unwrap().overlay.clone();
    // Nothing to draw (every item switched off) counts as hidden.
    let want = cfg.enabled && cfg.items.iter().any(|i| i.enabled) && (!cfg.only_in_game || in_game);
    let existing = app.get_webview_window(LABEL);
    if !want {
        if let Some(w) = existing {
            if w.is_visible().unwrap_or(false) {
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
                eprintln!("OSD penceresi açılamadı: {e}");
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
