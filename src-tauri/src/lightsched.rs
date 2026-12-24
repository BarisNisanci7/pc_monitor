//! Light scheduling: turn the lights off while the screen is locked, after a stretch
//! without keyboard / mouse input, or during set hours. The decision is pure (`off_reason`);
//! the probes below read the system. The lighting loop simply applies "off" while a reason
//! holds and the user's own mode again afterwards.

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, UOI_NAME,
};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LightSchedule {
    pub off_when_locked: bool,
    /// Minutes without input before the lights go off; 0 = never.
    pub idle_minutes: u32,
    pub hours_enabled: bool,
    /// "HH:MM", local time. The window may cross midnight (23:00 → 07:00).
    pub off_from: String,
    pub off_to: String,
}

impl Default for LightSchedule {
    fn default() -> Self {
        Self {
            off_when_locked: false,
            idle_minutes: 0,
            hours_enabled: false,
            off_from: "23:00".into(),
            off_to: "07:00".into(),
        }
    }
}

/// "HH:MM" → minutes after midnight.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn validate(s: &LightSchedule) -> Result<(), String> {
    if s.idle_minutes > 240 {
        return Err("Boşta kalma süresi en fazla 240 dakika olabilir".into());
    }
    if s.hours_enabled {
        check_hours(&s.off_from, &s.off_to)?;
    }
    Ok(())
}

pub fn check_hours(from: &str, to: &str) -> Result<(), String> {
    let (Some(a), Some(b)) = (parse_hhmm(from), parse_hhmm(to)) else {
        return Err("Saatler SS:DD biçiminde olmalı (ör. 23:00)".into());
    };
    if a == b {
        return Err("Başlangıç ve bitiş saati aynı olamaz".into());
    }
    Ok(())
}

/// True when `now` (minutes after midnight) is inside [from, to), wrapping past midnight.
pub fn in_window(now: u32, from: u32, to: u32) -> bool {
    if from <= to {
        now >= from && now < to
    } else {
        now >= from || now < to
    }
}

/// The same for "HH:MM" texts; false when they are unusable.
pub fn in_hours(now: u32, from: &str, to: &str) -> bool {
    matches!((parse_hhmm(from), parse_hhmm(to)), (Some(a), Some(b)) if a != b && in_window(now, a, b))
}

/// What the system looks like right now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Probe {
    pub locked: bool,
    pub idle_secs: u32,
    pub minute_of_day: u32,
    pub in_game: bool,
}

/// Why the lights should be off now, if they should.
pub fn off_reason(s: &LightSchedule, p: &Probe) -> Option<&'static str> {
    if s.off_when_locked && p.locked {
        return Some("locked");
    }
    // A game played with a controller leaves no keyboard / mouse input behind.
    if s.idle_minutes > 0 && !p.in_game && p.idle_secs >= s.idle_minutes * 60 {
        return Some("idle");
    }
    (s.hours_enabled && in_hours(p.minute_of_day, &s.off_from, &s.off_to)).then_some("hours")
}

/// The lock screen (and a UAC prompt) runs on the secure desktop, which a normal
/// process cannot open; the user's own desktop is called "Default".
pub fn input_desktop_is_default() -> bool {
    unsafe {
        // DESKTOP_READOBJECTS
        let h = OpenInputDesktop(0, 0, 0x0001);
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 64];
        let mut need = 0u32;
        let ok = GetUserObjectInformationW(h, UOI_NAME, buf.as_mut_ptr() as *mut _, (buf.len() * 2) as u32, &mut need) != 0;
        CloseDesktop(h);
        ok && crate::util::from_wide(&buf).eq_ignore_ascii_case("Default")
    }
}

pub fn idle_secs() -> u32 {
    unsafe {
        let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut li) == 0 {
            return 0;
        }
        GetTickCount().wrapping_sub(li.dwTime) / 1000
    }
}

pub fn minute_of_day() -> u32 {
    unsafe {
        let mut t: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut t);
        t.wHour as u32 * 60 + t.wMinute as u32
    }
}

/// Reads the system once a tick; the lock needs two ticks in a row, so a passing UAC
/// prompt does not blink the lights.
#[derive(Default)]
pub struct Watch {
    off_desktop_ticks: u32,
}

impl Watch {
    pub fn probe(&mut self, in_game: bool) -> Probe {
        if input_desktop_is_default() {
            self.off_desktop_ticks = 0;
        } else {
            self.off_desktop_ticks += 1;
        }
        Probe { locked: self.off_desktop_ticks >= 2, idle_secs: idle_secs(), minute_of_day: minute_of_day(), in_game }
    }
}
