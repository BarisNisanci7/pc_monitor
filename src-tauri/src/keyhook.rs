//! One low-level keyboard hook for the whole app: swallows the Windows keys while a game
//! is in front (game mode option), applies key remaps and starts macros on their hotkeys.
//! The hook thread starts the first time something needs it and then stays; with nothing
//! to do it only passes keys on. Keys the app types itself (SendInput) are marked injected
//! and never touched again, so a remap or macro can't trigger itself.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYUP, WM_SYSKEYUP,
};

pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;

pub const MOD_CTRL: u8 = 1;
pub const MOD_ALT: u8 = 2;
pub const MOD_SHIFT: u8 = 4;
pub const MOD_WIN: u8 = 8;

// ---------- settings ----------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KeyRemap {
    pub from: u32,
    /// 0 = the key does nothing.
    pub to: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum MacroStep {
    /// Press and release a key, with modifiers held (MOD_* bits).
    Key { vk: u32, #[serde(default)] mods: u8 },
    /// Type text as it is (any language, no keyboard layout involved).
    Text { text: String },
    Delay { ms: u32 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Hotkey: a key plus MOD_* bits.
    pub vk: u32,
    pub mods: u8,
    pub steps: Vec<MacroStep>,
}

impl Default for Macro {
    fn default() -> Self {
        Self { id: String::new(), name: String::new(), enabled: true, vk: 0, mods: 0, steps: vec![] }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct KeysConfig {
    pub remaps_enabled: bool,
    pub remaps: Vec<KeyRemap>,
    pub macros_enabled: bool,
    pub macros: Vec<Macro>,
}

fn is_modifier(vk: u32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5 | VK_LWIN | VK_RWIN)
}

pub fn validate(c: &KeysConfig) -> Result<(), String> {
    let mut froms = HashSet::new();
    for r in &c.remaps {
        if r.from == 0 || r.from > 0xFE || r.to > 0xFE {
            return Err("Geçersiz tuş kodu".into());
        }
        if r.from == r.to {
            return Err("Bir tuş kendisine atanamaz".into());
        }
        if !froms.insert(r.from) {
            return Err("Aynı tuş iki kez yeniden atanmış".into());
        }
    }
    let mut hotkeys = HashSet::new();
    for m in &c.macros {
        if m.name.trim().is_empty() {
            return Err("Makronun adı boş olamaz".into());
        }
        if m.vk == 0 || m.vk > 0xFE || is_modifier(m.vk) {
            return Err(format!("“{}”: kısayol tuşu seçilmemiş", m.name));
        }
        if m.enabled && !hotkeys.insert((m.vk, m.mods)) {
            return Err(format!("“{}”: bu kısayol başka bir makroda da var", m.name));
        }
        if m.steps.is_empty() || m.steps.len() > 200 {
            return Err(format!("“{}”: 1–200 adım olmalı", m.name));
        }
        for s in &m.steps {
            match s {
                MacroStep::Key { vk, .. } if *vk == 0 || *vk > 0xFE => return Err(format!("“{}”: geçersiz tuş", m.name)),
                MacroStep::Text { text } if text.is_empty() || text.chars().count() > 500 => {
                    return Err(format!("“{}”: metin 1–500 karakter olmalı", m.name))
                }
                MacroStep::Delay { ms } if *ms > 10_000 => return Err(format!("“{}”: bekleme en fazla 10 sn", m.name)),
                _ => {}
            }
        }
    }
    Ok(())
}

// ---------- hook state ----------

static BLOCK_WIN: AtomicBool = AtomicBool::new(false);
static REMAPS: RwLock<Option<HashMap<u32, u32>>> = RwLock::new(None);
static MACROS: RwLock<Vec<Macro>> = RwLock::new(Vec::new());
/// Hotkey keys swallowed on the way down, so their key-up is swallowed too.
static HELD: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
static STARTED: OnceLock<()> = OnceLock::new();

/// Swallow the Windows keys from now on (true) or let them through again.
pub fn set_block_win(on: bool) {
    if on {
        ensure_started();
    }
    BLOCK_WIN.store(on, Ordering::Relaxed);
}

pub fn win_blocked() -> bool {
    BLOCK_WIN.load(Ordering::Relaxed)
}

/// Replaces the remap table (virtual-key code → virtual-key code); empty turns remapping off.
pub fn set_remaps(map: HashMap<u32, u32>) {
    let on = !map.is_empty();
    *REMAPS.write().unwrap() = on.then_some(map);
    if on {
        ensure_started();
    }
}

/// Puts the saved key settings into effect.
pub fn configure(c: &KeysConfig) {
    let map = if c.remaps_enabled { c.remaps.iter().map(|r| (r.from, r.to)).collect() } else { HashMap::new() };
    set_remaps(map);
    let macros: Vec<Macro> = if c.macros_enabled { c.macros.iter().filter(|m| m.enabled).cloned().collect() } else { vec![] };
    let any = !macros.is_empty();
    *MACROS.write().unwrap() = macros;
    if any {
        ensure_started();
    }
}

/// What the hook does with one key event (pure; unit-tested).
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Swallow,
    Replace(u32),
}

pub fn decide(vk: u32, injected: bool, block_win: bool, remaps: Option<&HashMap<u32, u32>>) -> Verdict {
    if injected {
        return Verdict::Pass;
    }
    if block_win && (vk == VK_LWIN || vk == VK_RWIN) {
        return Verdict::Swallow;
    }
    match remaps.and_then(|m| m.get(&vk)) {
        Some(&0) => Verdict::Swallow,
        Some(&to) => Verdict::Replace(to),
        None => Verdict::Pass,
    }
}

/// The macro whose hotkey is this key with exactly these modifiers (pure; unit-tested).
pub fn match_macro(vk: u32, mods: u8, macros: &[Macro]) -> Option<usize> {
    macros.iter().position(|m| m.enabled && m.vk == vk && m.mods == mods)
}

fn down(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

fn mods_now() -> u8 {
    let mut m = 0;
    if down(0x11) {
        m |= MOD_CTRL;
    }
    if down(0x12) {
        m |= MOD_ALT;
    }
    if down(0x10) {
        m |= MOD_SHIFT;
    }
    if down(VK_LWIN as i32) || down(VK_RWIN as i32) {
        m |= MOD_WIN;
    }
    m
}

// ---------- typing ----------

/// Keys whose scan codes carry the "extended" flag (arrows, Insert/Delete/Home/End/PgUp/PgDn, right Ctrl/Alt, Win…).
fn extended(vk: u32) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0xA3 | 0xA5 | 0x6F | 0x90)
}

fn key_input(vk: u32, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk as u16, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32);
        }
    }
}

/// Types one key down or up through SendInput.
pub fn send_key(vk: u32, up: bool) {
    send(&[key_input(vk, up)]);
}

fn mod_keys(mods: u8) -> Vec<u32> {
    [(MOD_CTRL, 0x11), (MOD_ALT, 0x12), (MOD_SHIFT, 0x10), (MOD_WIN, VK_LWIN)].into_iter().filter(|(b, _)| mods & b != 0).map(|(_, k)| k).collect()
}

/// The SendInput events for one macro step (pure apart from the INPUT layout; unit-tested).
pub fn step_inputs(step: &MacroStep) -> Vec<INPUT> {
    match step {
        MacroStep::Key { vk, mods } => {
            let m = mod_keys(*mods);
            let mut v: Vec<INPUT> = m.iter().map(|&k| key_input(k, false)).collect();
            v.push(key_input(*vk, false));
            v.push(key_input(*vk, true));
            v.extend(m.iter().rev().map(|&k| key_input(k, true)));
            v
        }
        MacroStep::Text { text } => text
            .encode_utf16()
            .flat_map(|u| {
                [false, true].map(|up| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT { wVk: 0, wScan: u, dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
                    },
                })
            })
            .collect(),
        MacroStep::Delay { .. } => vec![],
    }
}

fn run_macro(m: Macro) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return; // one at a time
    }
    std::thread::spawn(move || {
        // Wait (up to a second) for the hotkey's modifiers to be let go, or they'd combine with what we type.
        let until = Instant::now() + Duration::from_secs(1);
        while mods_now() != 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(15));
        }
        for s in &m.steps {
            match s {
                MacroStep::Delay { ms } => std::thread::sleep(Duration::from_millis(*ms as u64)),
                _ => {
                    send(&step_inputs(s));
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

// ---------- the hook ----------

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(lparam as *const KBDLLHOOKSTRUCT);
        let injected = k.flags & LLKHF_INJECTED != 0;
        let up = wparam as u32 == WM_KEYUP || wparam as u32 == WM_SYSKEYUP;
        if !injected {
            // Macro hotkeys first.
            let mut held = HELD.lock().unwrap();
            let held = held.get_or_insert_with(HashSet::new);
            if up {
                if held.remove(&k.vkCode) {
                    return 1;
                }
            } else if held.contains(&k.vkCode) {
                return 1; // auto-repeat of a hotkey being held
            } else if let Ok(macros) = MACROS.try_read() {
                if let Some(i) = match_macro(k.vkCode, mods_now(), &macros) {
                    held.insert(k.vkCode);
                    run_macro(macros[i].clone());
                    return 1;
                }
            }
        }
        let remaps = REMAPS.try_read().ok();
        let verdict = decide(k.vkCode, injected, BLOCK_WIN.load(Ordering::Relaxed), remaps.as_ref().and_then(|g| g.as_ref()));
        match verdict {
            Verdict::Pass => {}
            Verdict::Swallow => return 1,
            Verdict::Replace(to) => {
                send_key(to, up);
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

fn ensure_started() {
    STARTED.get_or_init(|| {
        std::thread::Builder::new()
            .name("keyhook".into())
            .spawn(|| unsafe {
                let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0);
                if h.is_null() {
                    crate::errlog::error("keyboard hook could not be installed");
                    return;
                }
                // A low-level hook is called on this thread, so it needs a message loop.
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            })
            .expect("keyhook thread");
    });
}
