//! Laptop battery: health, capacity, cycle count and the live charge / discharge rate,
//! read from the battery class driver (IOCTL_BATTERY_*). Needs no admin rights.
//! Desktops simply report no batteries.

use crate::util::from_wide;
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, GUID_DEVCLASS_BATTERY,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Power::{
    BatteryDeviceName, BatteryInformation, BatteryManufactureName, BATTERY_CAPACITY_RELATIVE,
    BATTERY_INFORMATION, BATTERY_QUERY_INFORMATION, BATTERY_QUERY_INFORMATION_LEVEL, BATTERY_STATUS,
    BATTERY_WAIT_STATUS, IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS,
    IOCTL_BATTERY_QUERY_TAG,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

const UNKNOWN_U32: u32 = 0xFFFF_FFFF;
const UNKNOWN_RATE: i32 = i32::MIN; // BATTERY_UNKNOWN_RATE = 0x80000000
const POWER_ON_LINE: u32 = 0x1;
const DISCHARGING: u32 = 0x2;
const CHARGING: u32 = 0x4;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BatteryInfo {
    pub name: String,
    pub manufacturer: String,
    /// Driver's chemistry code, e.g. "LION", "LiP".
    pub chemistry: String,
    pub design_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub remaining_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
    pub voltage_mv: Option<u32>,
    /// Positive while charging, negative while discharging.
    pub rate_mw: Option<i32>,
    pub on_ac: bool,
    /// "charging" | "discharging" | "full" | "idle" (plugged in, not charging).
    pub state: String,
    /// Full-charge capacity as a percentage of design capacity.
    pub health_pct: Option<f64>,
    pub charge_pct: Option<f64>,
    /// Time to empty while discharging, to full while charging.
    pub minutes_left: Option<u32>,
}

/// Values exactly as the driver reports them; `derive` turns them into `BatteryInfo`.
#[derive(Clone, Debug, Default)]
pub struct Raw {
    pub name: String,
    pub manufacturer: String,
    pub capabilities: u32,
    pub chemistry: [u8; 4],
    pub designed: u32,
    pub full: u32,
    pub cycle_count: u32,
    pub power_state: u32,
    pub capacity: u32,
    pub voltage: u32,
    pub rate: i32,
}

fn known(v: u32) -> Option<u32> {
    (v != UNKNOWN_U32 && v != 0).then_some(v)
}

pub fn derive(raw: &Raw) -> BatteryInfo {
    // Some drivers report percentages instead of mWh; those still give charge % and time,
    // but no energy figures.
    let relative = raw.capabilities & BATTERY_CAPACITY_RELATIVE != 0;
    let design = known(raw.designed);
    let full = known(raw.full);
    let remaining = (raw.capacity != UNKNOWN_U32).then_some(raw.capacity);
    let rate = (raw.rate != UNKNOWN_RATE).then_some(raw.rate);

    let on_ac = raw.power_state & POWER_ON_LINE != 0;
    let charge_pct = match (remaining, full) {
        (Some(r), Some(f)) => Some((r as f64 / f as f64 * 100.0).clamp(0.0, 100.0)),
        _ => None,
    };
    let state = if raw.power_state & CHARGING != 0 {
        "charging"
    } else if raw.power_state & DISCHARGING != 0 {
        "discharging"
    } else if on_ac && charge_pct.is_some_and(|c| c >= 99.0) {
        "full"
    } else {
        "idle"
    };

    let hours = match (state, rate, remaining, full) {
        ("discharging", Some(r), Some(rem), _) if r < 0 => Some(rem as f64 / -r as f64),
        ("charging", Some(r), Some(rem), Some(f)) if r > 0 && f > rem => Some((f - rem) as f64 / r as f64),
        _ => None,
    };
    // A rate that has only just started reporting can give absurd estimates.
    let minutes_left = hours.filter(|h| *h < 48.0).map(|h| (h * 60.0).round() as u32);

    let health_pct = match (design, full) {
        (Some(d), Some(f)) if !relative => Some(f as f64 / d as f64 * 100.0),
        _ => None,
    };
    let energy = |v: Option<u32>| if relative { None } else { v };

    BatteryInfo {
        name: raw.name.trim().to_string(),
        manufacturer: raw.manufacturer.trim().to_string(),
        chemistry: String::from_utf8_lossy(&raw.chemistry).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string(),
        design_mwh: energy(design),
        full_mwh: energy(full),
        remaining_mwh: energy(remaining),
        // Many drivers report 0 when they do not track cycles.
        cycle_count: (raw.cycle_count != 0 && raw.cycle_count != UNKNOWN_U32).then_some(raw.cycle_count),
        voltage_mv: known(raw.voltage),
        rate_mw: if relative { None } else { rate },
        on_ac,
        state: state.into(),
        health_pct,
        charge_pct,
        minutes_left,
    }
}

unsafe fn ioctl<I, O>(h: HANDLE, code: u32, input: &I, output: &mut O) -> bool {
    let mut got = 0u32;
    DeviceIoControl(
        h,
        code,
        input as *const I as *const _,
        size_of::<I>() as u32,
        output as *mut O as *mut _,
        size_of::<O>() as u32,
        &mut got,
        null_mut(),
    ) != 0
}

unsafe fn query_string(h: HANDLE, tag: u32, level: BATTERY_QUERY_INFORMATION_LEVEL) -> String {
    let q = BATTERY_QUERY_INFORMATION { BatteryTag: tag, InformationLevel: level, AtRate: 0 };
    let mut buf = [0u16; 128];
    if ioctl(h, IOCTL_BATTERY_QUERY_INFORMATION, &q, &mut buf) {
        from_wide(&buf)
    } else {
        String::new()
    }
}

unsafe fn read_one(path: &[u16]) -> Option<Raw> {
    let h = CreateFileW(
        path.as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null(),
        OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL,
        null_mut(),
    );
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let raw = (|| {
        let wait = 0u32;
        let mut tag = 0u32;
        if !ioctl(h, IOCTL_BATTERY_QUERY_TAG, &wait, &mut tag) || tag == 0 {
            return None;
        }
        let q = BATTERY_QUERY_INFORMATION { BatteryTag: tag, InformationLevel: BatteryInformation, AtRate: 0 };
        let mut info: BATTERY_INFORMATION = std::mem::zeroed();
        if !ioctl(h, IOCTL_BATTERY_QUERY_INFORMATION, &q, &mut info) {
            return None;
        }
        let ws = BATTERY_WAIT_STATUS { BatteryTag: tag, Timeout: 0, PowerState: 0, LowCapacity: 0, HighCapacity: 0 };
        let mut st: BATTERY_STATUS = std::mem::zeroed();
        if !ioctl(h, IOCTL_BATTERY_QUERY_STATUS, &ws, &mut st) {
            st = BATTERY_STATUS { PowerState: 0, Capacity: UNKNOWN_U32, Voltage: UNKNOWN_U32, Rate: UNKNOWN_RATE };
        }
        Some(Raw {
            name: query_string(h, tag, BatteryDeviceName),
            manufacturer: query_string(h, tag, BatteryManufactureName),
            capabilities: info.Capabilities,
            chemistry: info.Chemistry,
            designed: info.DesignedCapacity,
            full: info.FullChargedCapacity,
            cycle_count: info.CycleCount,
            power_state: st.PowerState,
            capacity: st.Capacity,
            voltage: st.Voltage,
            rate: st.Rate,
        })
    })();
    CloseHandle(h);
    raw
}

/// Every battery the system reports (usually one; empty on desktops).
pub fn read_all() -> Vec<BatteryInfo> {
    let mut out = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(&GUID_DEVCLASS_BATTERY, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set == -1 {
            return out;
        }
        for i in 0..8 {
            let mut did: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            did.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(set, null(), &GUID_DEVCLASS_BATTERY, i, &mut did) == 0 {
                break;
            }
            let mut need = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &did, null_mut(), 0, &mut need, null_mut());
            if need == 0 {
                continue;
            }
            // u64 storage keeps the detail struct suitably aligned.
            let mut buf = vec![0u64; (need as usize).div_ceil(8)];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &did, detail, need, null_mut(), null_mut()) == 0 {
                continue;
            }
            let path_ptr = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let max = (need as usize - 4) / 2;
            let len = (0..max).take_while(|&k| *path_ptr.add(k) != 0).count();
            let mut path: Vec<u16> = std::slice::from_raw_parts(path_ptr, len).to_vec();
            path.push(0);
            if let Some(raw) = read_one(&path) {
                out.push(derive(&raw));
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// Runs `powercfg /batteryreport` into `data_dir` and returns the HTML report's path.
pub fn write_report(data_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let path = data_dir.join("battery-report.html");
    let out = Command::new("powercfg")
        .arg("/batteryreport")
        .arg("/output")
        .arg(&path)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    // powercfg prints in the console code page, so its own message would come out garbled.
    if !out.status.success() || !path.is_file() {
        return Err(format!("Pil raporu oluşturulamadı (powercfg çıkış kodu {:?})", out.status.code()));
    }
    Ok(path)
}
