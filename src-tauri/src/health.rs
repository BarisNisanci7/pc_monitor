//! Settings of the computer itself that often stay wrong unnoticed: memory speed (EXPO / XMP),
//! Resizable BAR, PCIe links, Secure Boot, TPM, and the hardware errors Windows wrote down.
//! Reads only, and needs no administrator rights.

use crate::hardware::GpuInfo;
use crate::util::{from_wide, wide};
use serde::Serialize;
use std::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Free_Log_Conf_Handle, CM_Free_Res_Des_Handle, CM_Get_Child, CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW,
    CM_Get_First_Log_Conf, CM_Get_Next_Res_Des, CM_Get_Res_Des_Data, CM_Get_Res_Des_Data_Size, CM_Locate_DevNodeW, ResType_Mem, ResType_MemLarge, ALLOC_LOG_CONF,
    CM_GETIDLIST_FILTER_CLASS, CM_GETIDLIST_FILTER_PRESENT, MEM_LARGE_DES,
};
use windows_sys::Win32::Devices::Properties::{DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName, DEVPROPKEY};
use windows_sys::Win32::NetworkManagement::WiFi::{
    DEVPKEY_PciDevice_CurrentLinkSpeed, DEVPKEY_PciDevice_CurrentLinkWidth, DEVPKEY_PciDevice_MaxLinkSpeed, DEVPKEY_PciDevice_MaxLinkWidth,
};
use windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable;
use windows_sys::Win32::System::TpmBaseServices::{Tbsi_GetDeviceInfo, TPM_DEVICE_INFO};

/// PCIe generation and number of lanes.
pub type Lanes = (u32, u32);

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub kind: String,
    pub modules: u32,
    /// MT/s now.
    pub speed: u32,
    /// MT/s the modules are sold for, when the part number tells.
    pub rated: Option<u32>,
    pub slow: bool,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    Ok,
    /// Slower than the board allows even under load.
    Slow,
    /// Fewer lanes than the device has.
    Narrow,
    /// Not in use right now; saves power.
    Idle,
    /// As fast as the slot gets; the device could do more.
    Limited,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub gen: u32,
    pub width: u32,
    /// What the device itself can do.
    pub own_gen: u32,
    pub own_width: u32,
    pub state: LinkState,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Gpu {
    pub name: String,
    pub rebar: Option<bool>,
    /// The card is known to support it.
    pub rebar_expected: bool,
    pub link: Option<Link>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Ssd {
    pub name: String,
    pub link: Link,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub memory: Option<Memory>,
    pub gpus: Vec<Gpu>,
    pub ssds: Vec<Ssd>,
    /// None: the firmware does not have it (old BIOS mode).
    pub secure_boot: Option<bool>,
    /// "2.0"; None = no TPM, or switched off in the BIOS.
    pub tpm: Option<String>,
    /// None: the event log could not be read.
    pub errors: Option<Vec<crate::whea::Kind>>,
}

pub fn read(gpus: &[GpuInfo], now: u64) -> Health {
    Health {
        memory: memory(&firmware_table()),
        gpus: read_gpus(gpus),
        ssds: read_ssds(),
        secure_boot: secure_boot(),
        tpm: tpm(),
        errors: crate::whea::read(now.saturating_sub(crate::whea::SHOWN_MS)).map(|e| crate::whea::kinds(&e)),
    }
}

// ---------- memory ----------

/// One memory module as the BIOS describes it (SMBIOS type 17).
#[derive(Clone, Debug, PartialEq, Default)]
struct Module {
    kind: u8,
    speed: u32,
    part: String,
}

/// The modules in a table from `GetSystemFirmwareTable('RSMB')`; empty slots are left out.
fn modules(raw: &[u8]) -> Vec<Module> {
    let mut out = Vec::new();
    // Eight bytes of header: versions and length.
    let mut rest = raw.get(8..).unwrap_or_default();
    while rest.len() >= 4 {
        let (kind, len) = (rest[0], rest[1] as usize);
        if len < 4 || rest.len() < len {
            break;
        }
        let (fields, after) = rest.split_at(len);
        // The texts of an entry follow it and end with an empty one.
        let Some(end) = after.windows(2).position(|w| w == [0, 0]) else { break };
        if kind == 17 {
            let word = |at: usize| fields.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as u32);
            let long = |at: usize| fields.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let speed = match word(0x20) {
                0xFFFF => long(0x58),
                s => s,
            };
            if word(0x0C) != 0 && speed != 0 {
                let nth = fields.get(0x1A).map_or(0, |n| *n as usize);
                let part = after[..end].split(|b| *b == 0).nth(nth.wrapping_sub(1)).unwrap_or_default();
                out.push(Module { kind: fields[0x12], speed, part: String::from_utf8_lossy(part).trim().to_string() });
            }
        }
        rest = &after[end + 2..];
    }
    out
}

/// MT/s a memory kit is sold for, read from its part number. Only makers whose numbers tell;
/// what the BIOS calls the "maximum speed" is often the slow standard one.
fn rated_speed(part: &str) -> Option<u32> {
    let p = part.trim().to_ascii_uppercase();
    if !p.is_ascii() {
        return None;
    }
    let digits = |s: &str, n: usize| s.get(..n).filter(|d| d.bytes().all(|b| b.is_ascii_digit())).and_then(|d| d.parse::<u32>().ok());
    // "60" for 6000; the odd standard speeds are cut short.
    let hundreds = |s: &str| {
        digits(s, 2).map(|n| match n {
            21 => 2133,
            26 => 2666,
            29 => 2933,
            37 => 3733,
            _ => n * 100,
        })
    };
    let after = |starts: &[&str]| starts.iter().find_map(|s| p.strip_prefix(s));
    // Something like "G36C16U": the digits between a letter and "C".
    let between = |letter: char, n: usize| p.match_indices(letter).map(|(i, _)| &p[i + 1..]).find(|s| digits(s, n).is_some() && s[n..].starts_with('C') && digits(&s[n + 1..], 1).is_some());

    let speed = if let Some(rest) = after(&["F5-", "F4-"]) {
        digits(rest, 4) // G.Skill
    } else if let Some(rest) = after(&["KF5", "KF4", "HX4"]) {
        hundreds(rest) // Kingston
    } else if let Some(rest) = after(&["AX5U", "AX4U"]) {
        digits(rest, 4) // ADATA
    } else if p.starts_with("CM") {
        // Corsair: a letter, the speed, C or Z, the latency.
        (1..p.len()).find_map(|i| {
            let speed = digits(&p[i..], 4)?;
            let tail = &p[i + 4..];
            (p.as_bytes()[i - 1].is_ascii_alphabetic() && tail.starts_with(['C', 'Z']) && digits(&tail[1..], 2).is_some()).then_some(speed)
        })
    } else if p.starts_with("PV") {
        between('G', 3).and_then(|s| digits(s, 3)).map(|n| n * 10) // Patriot
    } else if after(&["BL", "CP"]).is_some() {
        between('G', 2).and_then(hundreds) // Crucial's overclocking kits
    } else {
        ["UD5-", "UD4-"].iter().find_map(|s| p.split_once(s)).and_then(|(_, rest)| digits(rest, 4)) // TeamGroup
    };
    speed.filter(|s| (2133..=12_000).contains(s))
}

fn memory(raw: &[u8]) -> Option<Memory> {
    let modules = modules(raw);
    let slowest = modules.iter().min_by_key(|m| m.speed)?;
    let rated = modules.iter().filter_map(|m| rated_speed(&m.part)).min();
    let near = |a: u32, b: u32| a.abs_diff(b) * 100 <= b * 3;
    // Some boards write the clock, half the transfer rate.
    let speed = if rated.is_some_and(|r| near(slowest.speed * 2, r)) { slowest.speed * 2 } else { slowest.speed };
    let kind = match slowest.kind {
        24 => "DDR3",
        26 => "DDR4",
        29 => "LPDDR3",
        30 => "LPDDR4",
        34 => "DDR5",
        35 => "LPDDR5",
        _ => "",
    };
    Some(Memory { kind: kind.into(), modules: modules.len() as u32, speed, rated, slow: rated.is_some_and(|r| speed < r && !near(speed, r)) })
}

fn firmware_table() -> Vec<u8> {
    const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
    unsafe {
        let size = GetSystemFirmwareTable(RSMB, 0, null_mut(), 0);
        let mut buf = vec![0u8; size as usize];
        let got = GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr(), size);
        buf.truncate(got.min(size) as usize);
        buf
    }
}

// ---------- PCIe ----------

/// `system_gen`: the fastest that card and board can do together, where known.
/// `loaded`: the best seen while the device was busy; links slow down when idle.
fn link(now: Lanes, own: Lanes, system_gen: Option<u32>, loaded: Option<Lanes>) -> Link {
    let (gen, width) = loaded.map_or(now, |l| (l.0.max(now.0), l.1.max(now.1)));
    let below = system_gen.is_some_and(|max| gen < max);
    let state = match () {
        _ if below && loaded.is_some() => LinkState::Slow,
        _ if width < own.1 => LinkState::Narrow,
        _ if below => LinkState::Idle,
        _ if gen < own.0 => LinkState::Limited,
        _ => LinkState::Ok,
    };
    Link { gen, width, own_gen: own.0, own_width: own.1, state }
}

/// Whether a graphics card supports Resizable BAR; None = built into the processor or unknown.
fn rebar_support(name: &str) -> Option<bool> {
    let name = name.to_uppercase().replace("(TM)", "").replace("(R)", "");
    let words: Vec<&str> = name.split_whitespace().collect();
    let after = |w: &str| words.iter().position(|x| *x == w).and_then(|i| words.get(i + 1)).copied();
    let model = |w: &str| after(w).and_then(|m| m.get(..4)).and_then(|m| m.parse::<u32>().ok());
    match () {
        _ if name.contains("NVIDIA") => Some(model("RTX").is_some_and(|m| (3000..=9999).contains(&m))),
        _ if after("RX").is_some() => Some(model("RX").is_some_and(|m| m >= 6000)),
        // "Arc A770" is a card, "Arc 140V" and plain "Arc" are built in.
        _ if after("ARC").is_some_and(|m| m.starts_with(['A', 'B']) && m[1..].parse::<u32>().is_ok()) => Some(true),
        _ => None,
    }
}

/// The biggest window of memory the processor sees of a device.
fn biggest_window(device: u32) -> Option<u64> {
    let mut best = None;
    unsafe {
        let mut conf = 0;
        if CM_Get_First_Log_Conf(&mut conf, device, ALLOC_LOG_CONF) != 0 {
            return None;
        }
        for kind in [ResType_Mem, ResType_MemLarge] {
            let (mut at, mut next, mut found) = (conf, 0, 0);
            while CM_Get_Next_Res_Des(&mut next, at, kind, &mut found, 0) == 0 {
                if at != conf {
                    CM_Free_Res_Des_Handle(at);
                }
                at = next;
                // The answer is longer than its header, and is refused unless all of it fits.
                let mut size = 0;
                if CM_Get_Res_Des_Data_Size(&mut size, at, 0) != 0 {
                    continue;
                }
                let mut buf = vec![0u8; (size as usize).max(size_of::<MEM_LARGE_DES>())];
                if CM_Get_Res_Des_Data(at, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, 0) == 0 {
                    // Both kinds start alike.
                    let d = (buf.as_ptr() as *const MEM_LARGE_DES).read_unaligned();
                    let (from, to) = (d.MLD_Alloc_Base, d.MLD_Alloc_End);
                    if to > from {
                        best = best.max(Some(to - from + 1));
                    }
                }
            }
            if at != conf {
                CM_Free_Res_Des_Handle(at);
            }
        }
        CM_Free_Log_Conf_Handle(conf);
    }
    best
}

/// The connected devices of a class.
fn devices(class: &str) -> Vec<u32> {
    let flags = CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT;
    let class = wide(class);
    unsafe {
        let mut len = 0;
        if CM_Get_Device_ID_List_SizeW(&mut len, class.as_ptr(), flags) != 0 {
            return Vec::new();
        }
        let mut ids = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(class.as_ptr(), ids.as_mut_ptr(), len, flags) != 0 {
            return Vec::new();
        }
        ids.split(|c| *c == 0)
            .filter(|id| !id.is_empty())
            .filter_map(|id| {
                let id: Vec<u16> = id.iter().copied().chain([0]).collect();
                let mut device = 0;
                (CM_Locate_DevNodeW(&mut device, id.as_ptr(), 0) == 0).then_some(device)
            })
            .collect()
    }
}

fn property(device: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    unsafe {
        let (mut kind, mut size) = (0, 0);
        CM_Get_DevNode_PropertyW(device, key, &mut kind, null_mut(), &mut size, 0);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        (CM_Get_DevNode_PropertyW(device, key, &mut kind, buf.as_mut_ptr(), &mut size, 0) == 0).then_some(buf)
    }
}

fn number(device: u32, key: &DEVPROPKEY) -> Option<u32> {
    property(device, key)?.first_chunk::<4>().map(|b| u32::from_le_bytes(*b)).filter(|n| *n > 0)
}

fn words(device: u32, key: &DEVPROPKEY) -> Option<String> {
    let wide: Vec<u16> = property(device, key)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(from_wide(&wide).trim().to_string()).filter(|s| !s.is_empty())
}

/// What a PCIe device uses now and what it can do.
fn lanes(device: u32) -> Option<(Lanes, Lanes)> {
    let get = |key| number(device, key);
    Some((
        (get(&DEVPKEY_PciDevice_CurrentLinkSpeed)?, get(&DEVPKEY_PciDevice_CurrentLinkWidth)?),
        (get(&DEVPKEY_PciDevice_MaxLinkSpeed)?, get(&DEVPKEY_PciDevice_MaxLinkWidth)?),
    ))
}

fn read_gpus(gpus: &[GpuInfo]) -> Vec<Gpu> {
    /// Without Resizable BAR the window is 256 MB.
    const SMALL: u64 = 256 << 20;
    let links = crate::gpu::links();
    let mut out: Vec<Gpu> = Vec::new();
    for device in devices("{4d36e968-e325-11ce-bfc1-08002be10318}") {
        let Some(name) = words(device, &DEVPKEY_Device_DeviceDesc) else { continue };
        if !gpus.iter().any(|g| g.name == name) || out.iter().any(|g| g.name == name) {
            continue;
        }
        let support = rebar_support(&name);
        // Other makers put a switch on the card, so Windows only sees the link inside it.
        let link = links.iter().find(|l| l.name == name).and_then(|l| Some(link(l.now, lanes(device)?.1, Some(l.system_gen), l.loaded)));
        out.push(Gpu {
            rebar: support.and_then(|_| biggest_window(device)).map(|size| size > SMALL),
            rebar_expected: support == Some(true),
            link,
            name,
        });
    }
    // Graphics built into the processor has nothing to tell here.
    out.retain(|g| g.rebar.is_some() || g.link.is_some());
    out
}

fn read_ssds() -> Vec<Ssd> {
    devices("{4d36e97b-e325-11ce-bfc1-08002be10318}")
        .into_iter()
        .filter_map(|controller| {
            let (now, own) = lanes(controller)?;
            let mut disk = 0;
            if unsafe { CM_Get_Child(&mut disk, controller, 0) } != 0 {
                return None;
            }
            Some(Ssd { name: words(disk, &DEVPKEY_Device_FriendlyName)?, link: link(now, own, None, None) })
        })
        .collect()
}

// ---------- firmware security ----------

fn secure_boot() -> Option<bool> {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State")
        .and_then(|k| k.get_value::<u32, _>("UEFISecureBootEnabled"))
        .ok()
        .map(|v| v != 0)
}

fn tpm() -> Option<String> {
    let mut info: TPM_DEVICE_INFO = unsafe { std::mem::zeroed() };
    let ok = unsafe { Tbsi_GetDeviceInfo(size_of::<TPM_DEVICE_INFO>() as u32, &mut info as *mut _ as *mut c_void) } == 0;
    match info.tpmVersion {
        _ if !ok => None,
        1 => Some("1.2".into()),
        2 => Some("2.0".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A raw table with one type 17 entry per (kind, speed, part); speed 0 = empty slot.
    fn table(modules: &[(u8, u16, &str)]) -> Vec<u8> {
        let mut t = Vec::new();
        // Something else first, without strings.
        t.extend([0u8, 6, 0, 0, 1, 2, 0, 0]);
        for (kind, speed, part) in modules {
            let mut e = vec![0u8; 0x28];
            e[0] = 17;
            e[1] = 0x28;
            e[0x0C..0x0E].copy_from_slice(&if *speed == 0 { 0u16 } else { 16384 }.to_le_bytes());
            e[0x12] = *kind;
            e[0x15..0x17].copy_from_slice(&4800u16.to_le_bytes());
            e[0x17] = 1;
            e[0x1A] = 2;
            e[0x20..0x22].copy_from_slice(&speed.to_le_bytes());
            t.extend(e);
            t.extend(b"MAKER\0");
            // A text is never empty here; the list just ends sooner.
            if !part.is_empty() {
                t.extend(part.as_bytes());
                t.push(0);
            }
            t.push(0);
        }
        t.extend([127u8, 4, 0, 0, 0, 0]);
        let mut raw = vec![0, 3, 7, 0];
        raw.extend((t.len() as u32).to_le_bytes());
        raw.extend(t);
        raw
    }

    #[test]
    fn modules_are_read_from_the_bios_table() {
        let raw = table(&[(34, 6000, "CMH48GX5M2E6000C36  "), (2, 0, ""), (34, 6000, "CMH48GX5M2E6000C36")]);
        let one = Module { kind: 34, speed: 6000, part: "CMH48GX5M2E6000C36".into() };
        assert_eq!(modules(&raw), [one.clone(), one]);
        // Broken or missing tables give nothing, and no crash.
        for cut in 0..raw.len() {
            let _ = modules(&raw[..cut]);
        }
        assert!(modules(&[]).is_empty());
    }

    #[test]
    fn part_numbers_tell_the_speed_a_kit_is_sold_for() {
        for (part, speed) in [
            ("CMH48GX5M2E6000C36", 6000),
            ("CMK32GX5M2B6000Z30", 6000),
            ("CMK32GX4M2B3200C16", 3200),
            ("F5-6000J3038F16G", 6000),
            ("F4-3600C16-16GTZNC", 3600),
            ("KF560C36-16", 6000),
            ("KF432C16BB/8", 3200),
            ("HX426C16FB3/8", 2666),
            ("UD5-6400", 6400),
            ("TEAMGROUP-UD4-3200", 3200),
            ("AX5U6000C3016G-CLAR", 6000),
            ("PVV532G600C36K", 6000),
            ("BL16G36C16U4B.M8FB1", 3600),
            ("CP16G60C36U5B", 6000),
        ] {
            assert_eq!(rated_speed(part), Some(speed), "{part}");
        }
        // Laptop and office modules carry other codes; a guess would be a false alarm.
        for part in ["", "M425R1GB4BB0-CQKOD", "HMCG66AGBSA095N", "CT16G56C46U5", "F3-12800CL9-4GBXL", "9905734-062.A00G", "Ü5-6000"] {
            assert_eq!(rated_speed(part), None, "{part}");
        }
    }

    #[test]
    fn memory_below_its_rated_speed_stands_out() {
        let read = |m: &[(u8, u16, &str)]| memory(&table(m)).unwrap();
        let fine = read(&[(34, 6000, "CMH48GX5M2E6000C36"), (34, 6000, "CMH48GX5M2E6000C36")]);
        assert_eq!(fine, Memory { kind: "DDR5".into(), modules: 2, speed: 6000, rated: Some(6000), slow: false });
        assert!(read(&[(34, 4800, "CMH48GX5M2E6000C36")]).slow);
        assert!(!read(&[(26, 2667, "HX426C16FB3/8")]).slow && !read(&[(34, 5986, "F5-6000J3038F16G")]).slow, "rounding");
        let unknown = read(&[(34, 4800, "M425R1GB4BB0-CQKOD")]);
        assert_eq!((unknown.rated, unknown.slow), (None, false));
        // Some boards write the clock, half the transfer rate.
        let half = read(&[(26, 1600, "CMK32GX4M2B3200C16")]);
        assert_eq!((half.speed, half.slow), (3200, false));
        // The slowest module sets the pace, also for what can be expected.
        let mixed = read(&[(34, 5600, "F5-5600J3636C16G"), (34, 5600, "F5-6000J3038F16G")]);
        assert_eq!((mixed.rated, mixed.slow), (Some(5600), false));
        assert_eq!(memory(&table(&[(2, 0, "")])), None);
    }

    #[test]
    fn a_link_is_judged_by_what_it_reaches_under_load() {
        let state = |now, own, system, loaded| link(now, own, system, loaded).state;
        assert_eq!(state((5, 16), (5, 16), Some(5), None), LinkState::Ok);
        assert_eq!(state((1, 16), (5, 16), Some(5), None), LinkState::Idle, "on the desktop");
        assert_eq!(state((1, 16), (5, 16), Some(5), Some((5, 16))), LinkState::Ok, "was fast in the game");
        assert_eq!(state((1, 16), (5, 16), Some(5), Some((3, 16))), LinkState::Slow);
        assert_eq!(state((4, 16), (5, 16), Some(4), None), LinkState::Limited, "an older board");
        assert_eq!(state((1, 8), (4, 16), Some(4), None), LinkState::Narrow);
        // SSDs have no reading under load.
        assert_eq!(state((3, 4), (4, 4), None, None), LinkState::Limited);
        assert_eq!(state((4, 2), (4, 4), None, None), LinkState::Narrow);
        let l = link((1, 16), (5, 16), Some(5), Some((5, 16)));
        assert_eq!((l.gen, l.width), (5, 16), "the best that was seen");
    }

    #[test]
    fn cards_that_should_have_resizable_bar_are_known() {
        for (name, expected) in [
            ("NVIDIA GeForce RTX 5080", Some(true)),
            ("NVIDIA GeForce RTX 3060 Laptop GPU", Some(true)),
            ("NVIDIA GeForce RTX 2070 SUPER", Some(false)),
            ("NVIDIA GeForce GTX 1660", Some(false)),
            ("AMD Radeon RX 7800 XT", Some(true)),
            ("AMD Radeon RX 580", Some(false)),
            ("AMD Radeon(TM) Graphics", None),
            ("AMD Radeon 780M Graphics", None),
            ("Intel(R) Arc(TM) A770 Graphics", Some(true)),
            ("Intel(R) Arc(TM) Graphics", None),
            ("Intel(R) Arc(TM) 140V GPU (16GB)", None),
            ("Intel(R) UHD Graphics 770", None),
        ] {
            assert_eq!(rebar_support(name), expected, "{name}");
        }
    }

    /// cargo test health:: -- --ignored --nocapture
    #[test]
    #[ignore = "reads this computer"]
    fn this_computer() {
        let started = std::time::Instant::now();
        let h = read(&crate::hardware::detect_gpus(), crate::util::now_ms());
        println!("{h:#?}\nin {} ms", started.elapsed().as_millis());
    }
}
