//! Disk health without admin rights: every physical drive's model and bus, and for NVMe
//! drives the SMART / health log (temperature, wear, spare, power-on hours, errors) through
//! IOCTL_STORAGE_QUERY_PROPERTY, which a drive opened with no access rights still answers.
//! SATA SMART needs admin (ATA pass-through); for those the bridge's sensors fill in.

use serde::Serialize;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::DeviceIoControl;

const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const STORAGE_DEVICE_PROPERTY: u32 = 0;
const STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY: u32 = 50;
const PROTOCOL_TYPE_NVME: u32 = 3;
const NVME_DATA_TYPE_LOG_PAGE: u32 = 2;
const NVME_LOG_PAGE_HEALTH_INFO: u32 = 2;
const BUS_NVME: u32 = 17;

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct NvmeHealth {
    pub critical_warning: u8,
    pub temp_c: Option<f32>,
    pub available_spare_pct: u8,
    pub spare_threshold_pct: u8,
    /// Share of the rated write endurance used; may pass 100.
    pub percentage_used: u8,
    pub data_read_gb: f64,
    pub data_written_gb: f64,
    pub power_cycles: u64,
    pub power_on_hours: u64,
    pub unsafe_shutdowns: u64,
    pub media_errors: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DiskHealth {
    pub index: u32,
    pub model: String,
    pub serial: String,
    pub firmware: String,
    /// "NVMe", "SATA", "USB", …
    pub bus: String,
    pub nvme: Option<NvmeHealth>,
    /// "good" | "warning" | "bad" | "unknown"
    pub verdict: String,
    /// Why the verdict is not "good".
    pub notes: Vec<String>,
}

fn bus_name(b: u32) -> &'static str {
    match b {
        1 => "SCSI",
        2 => "ATAPI",
        3 => "ATA",
        7 => "USB",
        8 => "RAID",
        10 => "SAS",
        11 => "SATA",
        12 => "SD",
        13 => "MMC",
        17 => "NVMe",
        _ => "Diğer",
    }
}

fn le(b: &[u8], off: usize, len: usize) -> u64 {
    // NVMe counters are 128-bit; anything above 64 bits is beyond a drive's lifetime.
    let n = len.min(8);
    let mut v = [0u8; 8];
    v[..n].copy_from_slice(&b[off..off + n]);
    u64::from_le_bytes(v)
}

/// Decodes the 512-byte NVMe SMART / Health Information log page (pure; unit-tested).
pub fn parse_nvme_health(p: &[u8]) -> Option<NvmeHealth> {
    if p.len() < 192 {
        return None;
    }
    let kelvin = u16::from_le_bytes([p[1], p[2]]);
    // One data unit is 1000 sectors of 512 bytes.
    let units_gb = |u: u64| u as f64 * 512_000.0 / 1e9;
    Some(NvmeHealth {
        critical_warning: p[0],
        temp_c: (kelvin > 0).then(|| kelvin as f32 - 273.15),
        available_spare_pct: p[3],
        spare_threshold_pct: p[4],
        percentage_used: p[5],
        data_read_gb: units_gb(le(p, 32, 16)),
        data_written_gb: units_gb(le(p, 48, 16)),
        power_cycles: le(p, 112, 16),
        power_on_hours: le(p, 128, 16),
        unsafe_shutdowns: le(p, 144, 16),
        media_errors: le(p, 160, 16),
    })
}

/// Turns a health log into a plain verdict with reasons (pure; unit-tested).
pub fn judge(h: &NvmeHealth) -> (&'static str, Vec<String>) {
    let mut notes = Vec::new();
    let mut bad = false;
    let mut warn = false;
    if h.critical_warning != 0 {
        bad = true;
        let w = h.critical_warning;
        if w & 0x01 != 0 {
            notes.push("Yedek alan eşiğin altına düştü".into());
        }
        if w & 0x02 != 0 {
            notes.push("Sıcaklık sınırın dışında".into());
        }
        if w & 0x04 != 0 {
            notes.push("Sürücü güvenilirliği düştü (medya / iç hata)".into());
        }
        if w & 0x08 != 0 {
            notes.push("Sürücü salt okunur moda geçti".into());
        }
        if w & 0x10 != 0 {
            notes.push("Geçici bellek yedeği arızalı".into());
        }
    }
    if h.media_errors > 0 {
        bad = true;
        notes.push(format!("{} medya / veri bütünlüğü hatası kaydedilmiş", h.media_errors));
    }
    if h.percentage_used >= 100 {
        warn = true;
        notes.push(format!("Üreticinin öngördüğü yazma ömrü doldu (%{})", h.percentage_used));
    } else if h.percentage_used >= 80 {
        warn = true;
        notes.push(format!("Yazma ömrünün %{}'i kullanılmış", h.percentage_used));
    }
    if h.spare_threshold_pct > 0 && h.available_spare_pct < h.spare_threshold_pct.saturating_add(10) && h.critical_warning & 0x01 == 0 {
        warn = true;
        notes.push(format!("Yedek alan azalıyor (%{})", h.available_spare_pct));
    }
    (if bad { "bad" } else if warn { "warning" } else { "good" }, notes)
}

unsafe fn query(h: HANDLE, input: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut got = 0u32;
    let ok = DeviceIoControl(
        h,
        IOCTL_STORAGE_QUERY_PROPERTY,
        input.as_ptr() as *const _,
        input.len() as u32,
        out.as_mut_ptr() as *mut _,
        out.len() as u32,
        &mut got,
        null_mut(),
    );
    (ok != 0).then_some(got as usize)
}

fn cstr_at(buf: &[u8], off: usize) -> String {
    if off == 0 || off >= buf.len() {
        return String::new();
    }
    let end = buf[off..].iter().position(|&c| c == 0).map(|p| off + p).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[off..end]).trim().to_string()
}

unsafe fn nvme_log(h: HANDLE) -> Option<NvmeHealth> {
    // STORAGE_PROPERTY_QUERY header (8) + STORAGE_PROTOCOL_SPECIFIC_DATA (40) + 512-byte log.
    let mut q = vec![0u8; 8 + 40 + 512];
    let put = |q: &mut Vec<u8>, off: usize, v: u32| q[off..off + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut q, 0, STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY);
    put(&mut q, 4, 0); // PropertyStandardQuery
    put(&mut q, 8, PROTOCOL_TYPE_NVME);
    put(&mut q, 12, NVME_DATA_TYPE_LOG_PAGE);
    put(&mut q, 16, NVME_LOG_PAGE_HEALTH_INFO);
    put(&mut q, 20, 0); // sub value
    put(&mut q, 24, 40); // ProtocolDataOffset (from the start of this struct)
    put(&mut q, 28, 512); // ProtocolDataLength
    let mut out = vec![0u8; 8 + 40 + 512];
    let got = query(h, &q, &mut out)?;
    // STORAGE_PROTOCOL_DATA_DESCRIPTOR: Version, Size, then the protocol-specific data echoed back.
    let off = u32::from_le_bytes(out[8 + 16..8 + 20].try_into().ok()?) as usize;
    let len = u32::from_le_bytes(out[8 + 20..8 + 24].try_into().ok()?) as usize;
    let start = 8 + off;
    if len < 192 || start + len > out.len() || start + len > got {
        return None;
    }
    parse_nvme_health(&out[start..start + len])
}

unsafe fn read_drive(index: u32) -> Option<DiskHealth> {
    let path: Vec<u16> = format!(r"\\.\PhysicalDrive{index}").encode_utf16().chain([0]).collect();
    // No access rights asked for: enough for property queries, and allowed without admin.
    let h = CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, null_mut());
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let result = (|| {
        let mut q = [0u8; 12];
        q[0..4].copy_from_slice(&STORAGE_DEVICE_PROPERTY.to_le_bytes());
        let mut out = vec![0u8; 1024];
        query(h, &q, &mut out)?;
        let rd = |o: usize| u32::from_le_bytes([out[o], out[o + 1], out[o + 2], out[o + 3]]) as usize;
        let vendor = cstr_at(&out, rd(12));
        let product = cstr_at(&out, rd(16));
        let firmware = cstr_at(&out, rd(20));
        let serial = cstr_at(&out, rd(24));
        let bus = rd(28) as u32;
        let model = if vendor.is_empty() || product.starts_with(&vendor) { product } else { format!("{vendor} {product}") };
        let nvme = if bus == BUS_NVME { nvme_log(h) } else { None };
        let (verdict, notes) = match &nvme {
            Some(n) => judge(n),
            None => ("unknown", vec![]),
        };
        Some(DiskHealth {
            index,
            model,
            serial: serial.trim_end_matches('.').to_string(),
            firmware,
            bus: bus_name(bus).into(),
            nvme,
            verdict: verdict.into(),
            notes,
        })
    })();
    CloseHandle(h);
    result
}

pub fn read_all() -> Vec<DiskHealth> {
    (0..16).filter_map(|i| unsafe { read_drive(i) }).collect()
}
