//! The monitors as Windows lists them, and their brightness over DDC/CI (VCP code 10h).
//! `GetMonitorCapabilities` is not asked: it takes seconds and says no more than the answer to
//! the brightness question itself, which comes in some 60 ms.

use crate::brightness::{key_of, tell_apart, Panel};
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::Devices::Display::{
    DestroyPhysicalMonitor, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, QueryDisplayConfig, SetVCPFeature,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    PHYSICAL_MONITOR, QDC_ONLY_ACTIVE_PATHS,
};
use windows_sys::Win32::Foundation::{BOOL, HANDLE, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, DISPLAY_DEVICEW, HDC, HMONITOR, MONITORINFOEXW};

const BRIGHTNESS: u8 = 0x10;
/// Messages get lost on the way now and then.
const TRIES: u32 = 3;
const BETWEEN: Duration = Duration::from_millis(50);

struct Monitor {
    handle: HANDLE,
    key: String,
    name: String,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe { DestroyPhysicalMonitor(self.handle) };
    }
}

fn try_often<T>(ask: impl Fn() -> Option<T>) -> Option<T> {
    (0..TRIES).find_map(|n| {
        if n > 0 {
            std::thread::sleep(BETWEEN);
        }
        ask()
    })
}

impl Panel for Monitor {
    fn key(&self) -> &str {
        &self.key
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn get(&self) -> Option<(u32, u32)> {
        try_often(|| {
            let (mut now, mut max) = (0, 0);
            let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(self.handle, BRIGHTNESS, null_mut(), &mut now, &mut max) };
            (ok != 0).then_some((now, max))
        })
    }

    fn set(&self, value: u32) {
        try_often(|| (unsafe { SetVCPFeature(self.handle, BRIGHTNESS, value) } != 0).then_some(()));
    }
}

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(&wide[..wide.iter().position(|c| *c == 0).unwrap_or(wide.len())])
}

/// Every connected monitor, ready to be asked.
pub fn monitors() -> Vec<Box<dyn Panel>> {
    open().into_iter().map(|m| Box::new(m) as Box<dyn Panel>).collect()
}

fn open() -> Vec<Monitor> {
    let names = friendly_names();
    let mut out: Vec<Monitor> = Vec::new();
    for screen in desktop_monitors() {
        let Some(info) = info(screen) else { continue };
        // Mirrored monitors share one screen; both lists then have them in the same order.
        let mut devices = attached(&info.szDevice).into_iter();
        for handle in physical(screen) {
            // Owned from here on, so that the handle is closed whatever comes.
            let mut m = Monitor { handle, key: String::new(), name: String::new() };
            let Some(path) = devices.next() else { continue };
            let Some(key) = key_of(&path) else { continue };
            m.name = names.get(&path.to_lowercase()).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| text(&info.szDevice).trim_start_matches(r"\\.\").to_string());
            m.key = key;
            out.push(m);
        }
    }
    let mut names: Vec<String> = out.iter().map(|m| m.name.clone()).collect();
    tell_apart(&mut names);
    for (m, name) in out.iter_mut().zip(names) {
        m.name = name;
    }
    out
}

fn desktop_monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        (*(list as *mut Vec<HMONITOR>)).push(monitor);
        1
    }
    let mut list: Vec<HMONITOR> = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(add), &mut list as *mut _ as LPARAM) };
    list
}

fn physical(screen: HMONITOR) -> Vec<HANDLE> {
    unsafe {
        let mut count = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count) == 0 || count == 0 {
            return Vec::new();
        }
        let mut list = vec![std::mem::zeroed::<PHYSICAL_MONITOR>(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(screen, count, list.as_mut_ptr()) == 0 {
            return Vec::new();
        }
        list.iter().map(|m| m.hPhysicalMonitor).collect()
    }
}

/// One screen of the desktop.
pub struct Screen {
    /// `\\.\DISPLAY1`, for the display settings functions.
    pub device: [u16; 32],
    /// Empty when the monitor does not say.
    pub name: String,
    pub primary: bool,
}

/// The screens in the order that the overlay counts them.
pub fn screens() -> Vec<Screen> {
    let names = friendly_names();
    let mut out: Vec<Screen> = desktop_monitors()
        .into_iter()
        .filter_map(info)
        .map(|i| Screen {
            device: i.szDevice,
            name: screen_name(&attached(&i.szDevice), &names),
            // MONITORINFOF_PRIMARY
            primary: i.monitorInfo.dwFlags & 1 != 0,
        })
        .collect();
    let mut names: Vec<String> = out.iter().map(|s| s.name.clone()).collect();
    tell_apart(&mut names);
    for (s, name) in out.iter_mut().zip(names) {
        s.name = name;
    }
    out
}

/// Mirrored monitors share a screen, which then has the names of all of them.
fn screen_name(paths: &[String], names: &HashMap<String, String>) -> String {
    let known: Vec<&str> = paths.iter().filter_map(|p| names.get(&p.to_lowercase())).map(String::as_str).filter(|n| !n.is_empty()).collect();
    known.join(" + ")
}

fn info(screen: HMONITOR) -> Option<MONITORINFOEXW> {
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    (unsafe { GetMonitorInfoW(screen, &mut info as *mut MONITORINFOEXW as *mut _) } != 0).then_some(info)
}

/// Device paths of the monitors that show this screen.
fn attached(screen: &[u16; 32]) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut d: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        d.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        // EDD_GET_DEVICE_INTERFACE_NAME = 1
        if unsafe { EnumDisplayDevicesW(screen.as_ptr(), i, &mut d, 1) } == 0 {
            break;
        }
        // DISPLAY_DEVICE_ACTIVE
        if d.StateFlags & 0x1 != 0 {
            out.push(text(&d.DeviceID));
        }
    }
    out
}

/// The names the monitors give themselves ("LG ULTRAGEAR"), by device path in lower case.
fn friendly_names() -> HashMap<String, String> {
    let mut out = HashMap::new();
    unsafe {
        let (mut paths, mut modes) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) != 0 {
            return out;
        }
        let mut path = vec![std::mem::zeroed::<DISPLAYCONFIG_PATH_INFO>(); paths as usize];
        let mut mode = vec![std::mem::zeroed::<DISPLAYCONFIG_MODE_INFO>(); modes as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, path.as_mut_ptr(), &mut modes, mode.as_mut_ptr(), null_mut()) != 0 {
            return out;
        }
        for p in path.iter().take(paths as usize) {
            let mut n: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
            n.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            n.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            n.header.adapterId = p.targetInfo.adapterId;
            n.header.id = p.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut n.header) == 0 {
                out.insert(text(&n.monitorDevicePath).to_lowercase(), text(&n.monitorFriendlyDeviceName).trim().to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_goes_by_the_names_of_its_monitors() {
        let names = HashMap::from([("a#1".to_string(), "LG ULTRAGEAR".to_string()), ("b#2".into(), "TV".into()), ("c#3".into(), String::new())]);
        let of = |paths: &[&str]| screen_name(&paths.iter().map(|p| p.to_string()).collect::<Vec<_>>(), &names);
        assert_eq!(of(&["A#1"]), "LG ULTRAGEAR");
        // Mirrored on two monitors.
        assert_eq!(of(&["A#1", "B#2"]), "LG ULTRAGEAR + TV");
        // Laptop panels often have no name; the window then counts them.
        assert_eq!(of(&["C#3"]), "");
        assert_eq!(of(&["unknown"]), "");
    }

    /// Gives the real monitors the value they already have, so nothing changes to the eye:
    /// cargo test ddc:: -- --ignored --nocapture
    #[test]
    #[ignore = "asks the monitors of this computer"]
    fn the_monitors_of_this_computer_answer() {
        for _ in 0..2 {
            let started = std::time::Instant::now();
            let list = open();
            println!("opened in {} ms", started.elapsed().as_millis());
            for m in &list {
                let started = std::time::Instant::now();
                let before = m.get();
                println!("{} | {} | {before:?} in {} ms", m.key, m.name, started.elapsed().as_millis());
                let Some((now, _)) = before else { continue };
                let started = std::time::Instant::now();
                assert_ne!(unsafe { SetVCPFeature(m.handle, BRIGHTNESS, now) }, 0);
                println!("  written back in {} ms", started.elapsed().as_millis());
                assert_eq!(m.get(), before);
            }
            assert!(!list.is_empty());
        }
    }
}
