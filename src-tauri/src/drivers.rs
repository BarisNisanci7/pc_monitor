//! Driver and BIOS versions/dates from the registry (no admin needed), with the vendor's
//! own download page for each. Only real hardware is listed (PCI / USB / HD Audio
//! devices), not Windows' virtual adapters.

use serde::Serialize;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DriverInfo {
    /// "gpu" | "net" | "audio" | "bluetooth" | "storage" | "chipset"
    pub category: String,
    pub device: String,
    pub version: String,
    /// ISO date (YYYY-MM-DD) when known.
    pub date: Option<String>,
    pub provider: String,
    /// The vendor's download page, when there is one.
    pub update_url: Option<String>,
    /// Devices this driver package covers (chipset rows are grouped).
    pub count: u32,
}

/// A FILETIME (100 ns since 1601) as "YYYY-MM-DD" (pure; unit-tested).
pub fn filetime_date(ft: u64) -> Option<String> {
    if ft == 0 {
        return None;
    }
    // Days since 1970-01-01, then the civil-from-days algorithm (H. Hinnant).
    let days = (ft / 10_000_000 / 86_400) as i64 - 134_774;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (1990..=2100).contains(&y).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareInfo {
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: Option<String>,
    pub system_vendor: String,
    pub system_model: String,
    /// The computer maker's support page.
    pub support_url: Option<String>,
    pub drivers: Vec<DriverInfo>,
}

const CLASSES: [(&str, &str); 7] = [
    ("gpu", "{4d36e968-e325-11ce-bfc1-08002be10318}"),
    ("net", "{4d36e972-e325-11ce-bfc1-08002be10318}"),
    ("audio", "{4d36e96c-e325-11ce-bfc1-08002be10318}"),
    ("bluetooth", "{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}"),
    ("storage", "{4d36e97b-e325-11ce-bfc1-08002be10318}"),
    ("storage", "{4d36e96a-e325-11ce-bfc1-08002be10318}"),
    ("chipset", "{4d36e97d-e325-11ce-bfc1-08002be10318}"),
];

/// Vendor download pages. Also the allow-list for opening links from the UI.
const VENDOR_PAGES: [(&str, &str); 4] = [
    ("nvidia", "https://www.nvidia.com/tr-tr/drivers/"),
    ("amd", "https://www.amd.com/en/support/download/drivers.html"),
    ("intel", "https://www.intel.com/content/www/us/en/support/detect.html"),
    ("realtek", "https://www.realtek.com/Download/Index"),
];

const MAKER_PAGES: [(&str, &str); 11] = [
    ("monster", "https://www.monsternotebook.com.tr/"),
    ("lenovo", "https://pcsupport.lenovo.com/"),
    ("asus", "https://www.asus.com/support/"),
    ("msi", "https://www.msi.com/support/"),
    ("micro-star", "https://www.msi.com/support/"),
    ("dell", "https://www.dell.com/support/"),
    ("hp", "https://support.hp.com/"),
    ("acer", "https://www.acer.com/support/"),
    ("gigabyte", "https://www.gigabyte.com/Support"),
    ("casper", "https://www.casper.com.tr/destek"),
    ("samsung", "https://www.samsung.com/support/"),
];

pub fn vendor_page(provider: &str) -> Option<&'static str> {
    let p = provider.to_lowercase();
    VENDOR_PAGES.iter().find(|(k, _)| p.contains(k)).map(|(_, u)| *u)
}

pub fn maker_page(maker: &str) -> Option<&'static str> {
    let m = maker.to_lowercase();
    MAKER_PAGES.iter().find(|(k, _)| m.split(|c: char| !c.is_alphanumeric() && c != '-').any(|w| w == *k)).map(|(_, u)| *u)
}

/// True for the links this module hands out (only these are opened).
pub fn is_known_url(url: &str) -> bool {
    VENDOR_PAGES.iter().chain(MAKER_PAGES.iter()).any(|(_, u)| *u == url)
}

/// "M-D-YYYY" (driver dates) or "MM/DD/YYYY" (BIOS) → "YYYY-MM-DD" (pure; unit-tested).
pub fn iso_date(s: &str) -> Option<String> {
    let parts: Vec<u32> = s.trim().split(['-', '/']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [m, d, y] = parts[..] else { return None };
    ((1..=12).contains(&m) && (1..=31).contains(&d) && (1990..=2100).contains(&y)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

/// Which installed drivers are worth showing (pure; unit-tested).
pub fn keep(category: &str, matching_id: &str, provider: &str) -> bool {
    let id = matching_id.to_ascii_lowercase();
    let hardware = id.starts_with("pci\\") || id.starts_with("usb\\") || id.starts_with("hdaudio\\");
    if !hardware {
        return false;
    }
    // Chipset: the system class holds dozens of inbox Windows entries; only vendor drivers matter.
    !(category == "chipset" && provider.eq_ignore_ascii_case("microsoft"))
}

pub fn read() -> FirmwareInfo {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let bios = hklm.open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS").ok();
    let bv = |n: &str| bios.as_ref().and_then(|k| k.get_value::<String, _>(n).ok()).unwrap_or_default().trim().to_string();
    let system_vendor = bv("SystemManufacturer");
    let mut drivers: Vec<DriverInfo> = Vec::new();
    for (cat, guid) in CLASSES {
        let Ok(class) = hklm.open_subkey(format!(r"SYSTEM\CurrentControlSet\Control\Class\{guid}")) else { continue };
        for sub in class.enum_keys().flatten() {
            let Ok(k) = class.open_subkey(&sub) else { continue };
            let get = |n: &str| k.get_value::<String, _>(n).unwrap_or_default().trim().to_string();
            let device = get("DriverDesc");
            let provider = get("ProviderName");
            if device.is_empty() || !keep(cat, &get("MatchingDeviceId"), &provider) {
                continue;
            }
            let version = get("DriverVersion");
            if drivers.iter().any(|d| d.device == device && d.version == version) {
                continue;
            }
            // Chipset INFs cover dozens of devices with one version: one row per package.
            if cat == "chipset" {
                if let Some(d) = drivers.iter_mut().find(|d| d.category == "chipset" && d.provider == provider && d.version == version) {
                    d.count += 1;
                    continue;
                }
            }
            let date = iso_date(&get("DriverDate")).or_else(|| {
                let raw = k.get_raw_value("DriverDateData").ok()?;
                let ft = u64::from_le_bytes(raw.bytes.get(..8)?.try_into().ok()?);
                filetime_date(ft)
            });
            drivers.push(DriverInfo {
                category: cat.into(),
                update_url: vendor_page(&provider).or_else(|| vendor_page(&device)).map(String::from),
                device,
                version,
                date,
                provider,
                count: 1,
            });
        }
    }
    FirmwareInfo {
        bios_vendor: bv("BIOSVendor"),
        bios_version: bv("BIOSVersion"),
        bios_date: iso_date(&bv("BIOSReleaseDate")),
        support_url: maker_page(&system_vendor).map(String::from),
        system_vendor,
        system_model: bv("SystemProductName"),
        drivers,
    }
}

pub fn open(url: &str) -> Result<(), String> {
    if !is_known_url(url) {
        return Err("Geçersiz adres".into());
    }
    std::process::Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}
