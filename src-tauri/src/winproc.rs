//! Process priority / affinity, power plans and foreground-window helpers.

use crate::util::from_wide;
use serde::Serialize;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetPriorityClass, GetProcessAffinityMask, OpenProcess, SetPriorityClass,
    SetProcessAffinityMask,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const PROCESS_SET_INFORMATION: u32 = 0x0200;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

pub fn priority_from_name(name: &str) -> Option<u32> {
    Some(match name {
        "idle" => 0x40,
        "belowNormal" => 0x4000,
        "normal" => 0x20,
        "aboveNormal" => 0x8000,
        "high" => 0x80,
        "realtime" => 0x100,
        _ => return None,
    })
}

pub fn priority_name(class: u32) -> Option<&'static str> {
    Some(match class {
        0x40 => "idle",
        0x4000 => "belowNormal",
        0x20 => "normal",
        0x8000 => "aboveNormal",
        0x80 => "high",
        0x100 => "realtime",
        _ => return None,
    })
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn open(pid: u32, access: u32) -> Result<Handle, String> {
    if pid == 0 || pid == 4 {
        return Err("Sistem işlemi değiştirilemez".into());
    }
    let h = unsafe { OpenProcess(access, 0, pid) };
    if h.is_null() {
        let code = std::io::Error::last_os_error();
        Err(format!("İşlem açılamadı (PID {pid}): {code}"))
    } else {
        Ok(Handle(h))
    }
}

pub fn get_priority(pid: u32) -> Option<u32> {
    let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let c = unsafe { GetPriorityClass(h.0) };
    if c == 0 { None } else { Some(c) }
}

pub fn set_priority(pid: u32, class: u32) -> Result<(), String> {
    let h = open(pid, PROCESS_SET_INFORMATION)?;
    if unsafe { SetPriorityClass(h.0, class) } == 0 {
        return Err(format!("Öncelik ayarlanamadı (PID {pid}): {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

/// Returns (process mask, system mask).
pub fn get_affinity(pid: u32) -> Option<(usize, usize)> {
    let h = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    let mut pm: usize = 0;
    let mut sm: usize = 0;
    if unsafe { GetProcessAffinityMask(h.0, &mut pm, &mut sm) } == 0 {
        None
    } else {
        Some((pm, sm))
    }
}

pub fn set_affinity(pid: u32, mask: usize) -> Result<(), String> {
    let (_, system) = get_affinity(pid).ok_or_else(|| format!("İşleme erişilemiyor (PID {pid})"))?;
    let mask = mask & system;
    if mask == 0 {
        return Err("Maske bu sistemde hiçbir çekirdeği kapsamıyor".into());
    }
    let h = open(pid, PROCESS_SET_INFORMATION)?;
    if unsafe { SetProcessAffinityMask(h.0, mask) } == 0 {
        return Err(format!("Affinity ayarlanamadı (PID {pid}): {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

pub fn foreground_pid() -> Option<u32> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 { None } else { Some(pid) }
    }
}

// ---------- Power plans (powrprof) ----------

#[link(name = "powrprof")]
extern "system" {
    fn PowerEnumerate(
        root: *mut c_void,
        scheme: *const GUID,
        subgroup: *const GUID,
        access_flags: u32,
        index: u32,
        buffer: *mut u8,
        buffer_size: *mut u32,
    ) -> u32;
    fn PowerReadFriendlyName(
        root: *mut c_void,
        scheme: *const GUID,
        subgroup: *const GUID,
        setting: *const GUID,
        buffer: *mut u8,
        buffer_size: *mut u32,
    ) -> u32;
    fn PowerGetActiveScheme(root: *mut c_void, active: *mut *mut GUID) -> u32;
    fn PowerSetActiveScheme(root: *mut c_void, scheme: *const GUID) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(mem: *mut c_void) -> *mut c_void;
}

pub const PLAN_BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const PLAN_HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PowerPlan {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

fn guid_to_string(g: &GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1, g.data2, g.data3, g.data4[0], g.data4[1], g.data4[2], g.data4[3], g.data4[4],
        g.data4[5], g.data4[6], g.data4[7]
    )
}

fn guid_from_string(s: &str) -> Option<GUID> {
    let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return None;
    }
    let mut d4 = [0u8; 8];
    for (i, b) in d4.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[16 + i * 2..18 + i * 2], 16).ok()?;
    }
    Some(GUID {
        data1: u32::from_str_radix(&hex[0..8], 16).ok()?,
        data2: u16::from_str_radix(&hex[8..12], 16).ok()?,
        data3: u16::from_str_radix(&hex[12..16], 16).ok()?,
        data4: d4,
    })
}

/// Whether the calling thread shows a menu right now.
pub fn menu_open() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetGUIThreadInfo, GUITHREADINFO, GUI_INMENUMODE, GUI_POPUPMENUMODE};
    unsafe {
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        GetGUIThreadInfo(GetCurrentThreadId(), &mut info) != 0 && info.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE) != 0
    }
}

pub fn active_power_plan() -> Option<String> {
    unsafe {
        let mut p: *mut GUID = null_mut();
        if PowerGetActiveScheme(null_mut(), &mut p) != 0 || p.is_null() {
            return None;
        }
        let s = guid_to_string(&*p);
        LocalFree(p as *mut c_void);
        Some(s)
    }
}

pub fn list_power_plans() -> Vec<PowerPlan> {
    let active = active_power_plan();
    let mut out = Vec::new();
    unsafe {
        for index in 0..64u32 {
            let mut guid: GUID = std::mem::zeroed();
            let mut size = std::mem::size_of::<GUID>() as u32;
            // ACCESS_SCHEME = 16
            if PowerEnumerate(null_mut(), null(), null(), 16, index, &mut guid as *mut GUID as *mut u8, &mut size) != 0 {
                break;
            }
            let mut name_buf = vec![0u16; 512];
            let mut name_size = (name_buf.len() * 2) as u32;
            let name = if PowerReadFriendlyName(
                null_mut(),
                &guid,
                null(),
                null(),
                name_buf.as_mut_ptr() as *mut u8,
                &mut name_size,
            ) == 0
            {
                from_wide(&name_buf)
            } else {
                String::new()
            };
            let g = guid_to_string(&guid);
            out.push(PowerPlan {
                active: active.as_deref() == Some(g.as_str()),
                name: if name.is_empty() { g.clone() } else { name },
                guid: g,
            });
        }
    }
    out
}

pub fn set_power_plan(guid: &str) -> Result<(), String> {
    let g = guid_from_string(guid).ok_or_else(|| format!("Geçersiz güç planı: {guid}"))?;
    let rc = unsafe { PowerSetActiveScheme(null_mut(), &g) };
    if rc != 0 {
        return Err(format!("Güç planı değiştirilemedi (hata {rc})"));
    }
    Ok(())
}
