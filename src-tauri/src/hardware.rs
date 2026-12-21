//! Hardware auto-discovery: CPU topology (CCD / P-E cores), GPUs, RAM, monitors, disks.
//! Everything here degrades gracefully: a failed probe yields an empty/neutral value.

use crate::util::{fmt_mask, from_wide};
use serde::Serialize;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationAll, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CoreGroup {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub mask: String,
    pub logical_cpus: Vec<u32>,
    pub l3_kb: Option<u32>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CpuInfo {
    pub brand: String,
    pub vendor: String,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub topology: String,
    pub groups: Vec<CoreGroup>,
    pub game_mask: Option<String>,
    pub background_mask: Option<String>,
    pub base_mhz: u64,
    #[serde(skip)]
    pub game_mask_raw: Option<u64>,
    #[serde(skip)]
    pub background_mask_raw: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub vram_mb: Option<u64>,
    pub driver: Option<String>,
    pub nvml: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    /// Refresh rates offered at the current resolution, ascending.
    pub refresh_rates: Vec<u32>,
    pub primary: bool,
}

/// Refresh rates the display offers at the resolution and colour depth of `current`.
pub fn refresh_rates(device: &[u16], current: &DEVMODEW) -> Vec<u32> {
    let mut out = Vec::new();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(device.as_ptr(), i, &mut dm) == 0 {
                break;
            }
            i += 1;
            // 0 and 1 mean "hardware default"; they are not real rates.
            if dm.dmPelsWidth == current.dmPelsWidth
                && dm.dmPelsHeight == current.dmPelsHeight
                && dm.dmBitsPerPel == current.dmBitsPerPel
                && dm.dmDisplayFrequency > 1
            {
                out.push(dm.dmDisplayFrequency);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub kind: String,
    pub total_gb: f64,
    pub free_gb: f64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProfile {
    pub hostname: String,
    pub os_name: String,
    pub os_version: String,
    pub system_vendor: String,
    pub system_model: String,
    pub board_vendor: String,
    pub board_model: String,
    pub bios_version: String,
    pub cpu: CpuInfo,
    pub gpus: Vec<GpuInfo>,
    pub memory_total_mb: u64,
    pub monitors: Vec<MonitorInfo>,
    pub disks: Vec<DiskInfo>,
    pub is_admin: bool,
    pub is_laptop: bool,
}

struct RawTopology {
    /// (efficiency class, logical mask) per physical core
    cores: Vec<(u8, u64)>,
    /// (size in KB, logical mask) per L3 cache
    l3: Vec<(u32, u64)>,
}

fn read_raw_topology() -> RawTopology {
    let mut topo = RawTopology { cores: vec![], l3: vec![] };
    unsafe {
        let mut len: u32 = 0;
        GetLogicalProcessorInformationEx(RelationAll, null_mut(), &mut len);
        if len == 0 {
            return topo;
        }
        let mut buf = vec![0u8; len as usize];
        if GetLogicalProcessorInformationEx(
            RelationAll,
            buf.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
            &mut len,
        ) == 0
        {
            return topo;
        }
        let rd32 = |o: usize| u32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
        let rd64 = |o: usize| {
            let mut b = [0u8; 8];
            b.copy_from_slice(&buf[o..o + 8]);
            u64::from_le_bytes(b)
        };
        let mut off = 0usize;
        let total = len as usize;
        while off + 8 <= total {
            let rel = rd32(off);
            let size = rd32(off + 4) as usize;
            if size == 0 || off + size > total {
                break;
            }
            match rel {
                // RelationProcessorCore: Flags@8 EfficiencyClass@9 GroupMask.Mask@32
                0 if size >= 40 => topo.cores.push((buf[off + 9], rd64(off + 32))),
                // RelationCache: Level@8 CacheSize@12 GroupMask.Mask@40
                2 if size >= 48 && buf[off + 8] == 3 => {
                    let kb = rd32(off + 12) / 1024;
                    let mask = rd64(off + 40);
                    if !topo.l3.iter().any(|(_, m)| *m == mask) {
                        topo.l3.push((kb, mask));
                    }
                }
                _ => {}
            }
            off += size;
        }
    }
    topo.l3.sort_by_key(|(_, m)| m.trailing_zeros());
    topo
}

fn mask_cpus(mask: u64) -> Vec<u32> {
    (0..64).filter(|i| mask & (1u64 << i) != 0).collect()
}

fn group(id: &str, label: String, kind: &str, mask: u64, l3_kb: Option<u32>) -> CoreGroup {
    CoreGroup {
        id: id.into(),
        label,
        kind: kind.into(),
        mask: fmt_mask(mask),
        logical_cpus: mask_cpus(mask),
        l3_kb,
    }
}

pub fn detect_cpu(sys: &sysinfo::System) -> CpuInfo {
    let brand = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    let vendor = sys.cpus().first().map(|c| c.vendor_id().to_string()).unwrap_or_default();
    let base_mhz = sys.cpus().first().map(|c| c.frequency()).unwrap_or(0);
    let logical = sys.cpus().len() as u32;
    let raw = read_raw_topology();
    let physical = if raw.cores.is_empty() { logical } else { raw.cores.len() as u32 };
    let all_mask = raw.cores.iter().fold(0u64, |a, (_, m)| a | m);
    let all_mask = if all_mask == 0 {
        if logical >= 64 { u64::MAX } else { (1u64 << logical) - 1 }
    } else {
        all_mask
    };

    let mut groups = Vec::new();
    let mut topology = "uniform";
    let mut game = None;
    let mut background = None;

    let max_eff = raw.cores.iter().map(|(e, _)| *e).max().unwrap_or(0);
    let min_eff = raw.cores.iter().map(|(e, _)| *e).min().unwrap_or(0);
    let is_x3d = brand.to_uppercase().contains("X3D");

    if raw.l3.len() >= 2 {
        // One L3 per CCD on AMD.
        if is_x3d && raw.l3.len() == 2 {
            topology = "dualCcdX3d";
            // The V-Cache CCD reports the larger L3; if both match, CCD0 carries it.
            let v = if raw.l3[1].0 > raw.l3[0].0 { 1 } else { 0 };
            let f = 1 - v;
            groups.push(group(
                &format!("ccd{v}"),
                format!("CCD{v} · V-Cache ({} MB L3)", raw.l3[v].0 / 1024),
                "vcache",
                raw.l3[v].1,
                Some(raw.l3[v].0),
            ));
            groups.push(group(
                &format!("ccd{f}"),
                format!("CCD{f} · Frekans ({} MB L3)", raw.l3[f].0 / 1024),
                "frequency",
                raw.l3[f].1,
                Some(raw.l3[f].0),
            ));
            game = Some(raw.l3[v].1);
            background = Some(raw.l3[f].1);
        } else {
            topology = "multiCcd";
            for (i, (kb, mask)) in raw.l3.iter().enumerate() {
                groups.push(group(
                    &format!("ccd{i}"),
                    format!("CCD{i} ({} MB L3)", kb / 1024),
                    "all",
                    *mask,
                    Some(*kb),
                ));
            }
        }
    } else if max_eff != min_eff {
        topology = "hybrid";
        let p = raw.cores.iter().filter(|(e, _)| *e == max_eff).fold(0u64, |a, (_, m)| a | m);
        let e = all_mask & !p;
        let pc = raw.cores.iter().filter(|(e, _)| *e == max_eff).count();
        groups.push(group("pcores", format!("P-Core ({pc} çekirdek)"), "performance", p, None));
        groups.push(group(
            "ecores",
            format!("E-Core ({} çekirdek)", raw.cores.len() - pc),
            "efficiency",
            e,
            None,
        ));
        game = Some(p);
        background = Some(e);
    }
    if groups.is_empty() {
        groups.push(group(
            "all",
            format!("Tüm çekirdekler ({physical})"),
            "all",
            all_mask,
            raw.l3.first().map(|x| x.0),
        ));
    }

    CpuInfo {
        brand,
        vendor,
        physical_cores: physical,
        logical_cores: logical,
        topology: topology.into(),
        groups,
        game_mask: game.map(fmt_mask),
        background_mask: background.map(fmt_mask),
        base_mhz,
        game_mask_raw: game,
        background_mask_raw: background,
    }
}

fn gpu_vendor(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.contains("nvidia") || n.contains("geforce") || n.contains("quadro") {
        "nvidia"
    } else if n.contains("amd") || n.contains("radeon") {
        "amd"
    } else if n.contains("intel") {
        "intel"
    } else {
        "other"
    }
}

pub fn detect_gpus() -> Vec<GpuInfo> {
    let mut out: Vec<GpuInfo> = Vec::new();
    let class = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
    );
    if let Ok(class) = class {
        for sub in class.enum_keys().flatten() {
            let Ok(k) = class.open_subkey(&sub) else { continue };
            let Ok(name) = k.get_value::<String, _>("DriverDesc") else { continue };
            let lower = name.to_lowercase();
            if lower.contains("basic display")
                || lower.contains("remote display")
                || lower.contains("virtual")
                || lower.contains("parsec")
                || lower.contains("indirect")
            {
                continue;
            }
            if out.iter().any(|g| g.name == name) {
                continue;
            }
            let vram = k
                .get_value::<u64, _>("HardwareInformation.qwMemorySize")
                .ok()
                .or_else(|| {
                    k.get_raw_value("HardwareInformation.qwMemorySize").ok().and_then(|v| {
                        if v.bytes.len() >= 8 {
                            let mut b = [0u8; 8];
                            b.copy_from_slice(&v.bytes[..8]);
                            Some(u64::from_le_bytes(b))
                        } else {
                            None
                        }
                    })
                })
                .map(|b| b / 1024 / 1024)
                .filter(|mb| *mb > 0);
            out.push(GpuInfo {
                vendor: gpu_vendor(&name).into(),
                name,
                vram_mb: vram,
                driver: k.get_value::<String, _>("DriverVersion").ok(),
                nvml: false,
            });
        }
    }
    // Discrete cards first so "the GPU" of the dashboard is the gaming one.
    out.sort_by_key(|g| match g.vendor.as_str() {
        "nvidia" => 0,
        "amd" => 1,
        "intel" => 2,
        _ => 3,
    });
    out
}

pub fn detect_monitors() -> Vec<MonitorInfo> {
    let mut out = Vec::new();
    unsafe {
        let mut i = 0u32;
        loop {
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) == 0 {
                break;
            }
            i += 1;
            // DISPLAY_DEVICE_ATTACHED_TO_DESKTOP
            if dd.StateFlags & 0x1 == 0 {
                continue;
            }
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(dd.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) == 0 {
                continue;
            }
            let mut mon: DISPLAY_DEVICEW = std::mem::zeroed();
            mon.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            let name = if EnumDisplayDevicesW(dd.DeviceName.as_ptr(), 0, &mut mon, 0) != 0 {
                from_wide(&mon.DeviceString)
            } else {
                from_wide(&dd.DeviceName)
            };
            out.push(MonitorInfo {
                name,
                width: dm.dmPelsWidth,
                height: dm.dmPelsHeight,
                refresh_hz: dm.dmDisplayFrequency,
                refresh_rates: refresh_rates(&dd.DeviceName, &dm),
                // DISPLAY_DEVICE_PRIMARY_DEVICE
                primary: dd.StateFlags & 0x4 != 0,
            });
        }
    }
    out
}

fn bios_value(name: &str) -> String {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
        .and_then(|k| k.get_value::<String, _>(name))
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
}

fn is_laptop() -> bool {
    unsafe {
        let mut s: SystemPowerStatus = std::mem::zeroed();
        // BatteryFlag 128 = no system battery, 255 = unknown
        GetSystemPowerStatus(&mut s) != 0 && s.battery_flag != 128 && s.battery_flag != 255
    }
}

pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

pub fn detect() -> HardwareProfile {
    let mut sys = sysinfo::System::new();
    sys.refresh_cpu_all();
    sys.refresh_memory();
    let disks = sysinfo::Disks::new_with_refreshed_list()
        .iter()
        .map(|d| DiskInfo {
            name: d.name().to_string_lossy().to_string(),
            mount: d.mount_point().to_string_lossy().to_string(),
            kind: format!("{:?}", d.kind()),
            total_gb: d.total_space() as f64 / 1e9,
            free_gb: d.available_space() as f64 / 1e9,
        })
        .collect();

    HardwareProfile {
        hostname: sysinfo::System::host_name().unwrap_or_default(),
        os_name: sysinfo::System::long_os_version()
            .or_else(sysinfo::System::name)
            .unwrap_or_else(|| "Windows".into()),
        os_version: sysinfo::System::os_version().unwrap_or_default(),
        system_vendor: bios_value("SystemManufacturer"),
        system_model: bios_value("SystemProductName"),
        board_vendor: bios_value("BaseBoardManufacturer"),
        board_model: bios_value("BaseBoardProduct"),
        bios_version: bios_value("BIOSVersion"),
        cpu: detect_cpu(&sys),
        gpus: detect_gpus(),
        memory_total_mb: sys.total_memory() / 1024 / 1024,
        monitors: detect_monitors(),
        disks,
        is_admin: is_admin(),
        is_laptop: is_laptop(),
    }
}
