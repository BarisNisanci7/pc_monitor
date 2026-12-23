//! Network: per-adapter throughput from the interface counters (GetIfTable2) and a
//! round-trip time to a chosen host (ICMP echo). Neither needs admin rights.

use serde::Serialize;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY, IF_TYPE_ETHERNET_CSMACD,
    IF_TYPE_IEEE80211, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_TABLE2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NetAdapter {
    pub index: u32,
    /// Windows' connection name ("Wi-Fi", "Ethernet").
    pub name: String,
    /// The adapter itself ("Intel(R) Wi-Fi 6 AX201 160MHz").
    pub description: String,
    /// "wifi" | "ethernet" | "other"
    pub kind: String,
    pub connected: bool,
    pub link_mbps: Option<f64>,
    /// Bytes per second since the previous reading; None on the first one.
    pub rx_bps: Option<f64>,
    pub tx_bps: Option<f64>,
    pub rx_total: u64,
    pub tx_total: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NetSnapshot {
    pub adapters: Vec<NetAdapter>,
    pub ping_host: String,
    /// Round-trip time; None when the host did not answer within a second.
    pub ping_ms: Option<u32>,
    pub ping_error: Option<String>,
    pub wifi: Option<WifiInfo>,
    /// The running game's server, when the bridge sees its traffic.
    pub game: Option<GameNet>,
}

/// Previous counters per interface, for the rate.
static LAST: Mutex<Option<(Instant, HashMap<u32, (u64, u64)>)>> = Mutex::new(None);

fn wstr(w: &[u16]) -> String {
    let n = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..n])
}

/// Bytes per second between two counter readings (pure; unit-tested). A counter that went
/// backwards (adapter reset) gives None rather than a huge number.
pub fn rate(prev: u64, now: u64, secs: f64) -> Option<f64> {
    (secs > 0.0 && now >= prev).then(|| (now - prev) as f64 / secs)
}

/// Physical adapters (no loopback, virtual or filter interfaces), with rates since the last call.
pub fn adapters() -> Vec<NetAdapter> {
    let mut rows = Vec::new();
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table) != 0 || table.is_null() {
            return rows;
        }
        let n = (*table).NumEntries as usize;
        let first = (*table).Table.as_ptr();
        for i in 0..n {
            let r = &*first.add(i);
            let flags = r.InterfaceAndOperStatusFlags._bitfield;
            let hardware = flags & 0x01 != 0;
            let filter = flags & 0x02 != 0;
            let connector = flags & 0x04 != 0;
            if !hardware || filter || !connector || r.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let kind = match r.Type {
                IF_TYPE_IEEE80211 => "wifi",
                IF_TYPE_ETHERNET_CSMACD => "ethernet",
                _ => "other",
            };
            let connected = r.OperStatus == IfOperStatusUp;
            let link = r.ReceiveLinkSpeed.max(r.TransmitLinkSpeed);
            rows.push(NetAdapter {
                index: r.InterfaceIndex,
                name: wstr(&r.Alias),
                description: wstr(&r.Description),
                kind: kind.into(),
                connected,
                link_mbps: (connected && link > 0 && link != u64::MAX).then(|| link as f64 / 1e6),
                rx_bps: None,
                tx_bps: None,
                rx_total: r.InOctets,
                tx_total: r.OutOctets,
            });
        }
        FreeMibTable(table as *const _);
    }
    let now = Instant::now();
    let mut last = LAST.lock().unwrap();
    if let Some((at, prev)) = last.as_ref() {
        let secs = now.duration_since(*at).as_secs_f64();
        for a in rows.iter_mut() {
            if let Some(&(rx, tx)) = prev.get(&a.index) {
                a.rx_bps = rate(rx, a.rx_total, secs);
                a.tx_bps = rate(tx, a.tx_total, secs);
            }
        }
    }
    *last = Some((now, rows.iter().map(|a| (a.index, (a.rx_total, a.tx_total))).collect()));
    // Connected adapters first, then by name.
    rows.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
    rows
}

fn resolve_v4(host: &str) -> Result<Ipv4Addr, String> {
    if let Ok(IpAddr::V4(ip)) = host.parse::<IpAddr>() {
        return Ok(ip);
    }
    (host, 0)
        .to_socket_addrs()
        .map_err(|_| format!("“{host}” çözümlenemedi"))?
        .find_map(|a| match a.ip() {
            IpAddr::V4(ip) => Some(ip),
            _ => None,
        })
        .ok_or_else(|| format!("“{host}” için IPv4 adresi yok"))
}

/// One ICMP echo; Ok(None) = no answer within `timeout_ms`.
pub fn ping(host: &str, timeout_ms: u32) -> Result<Option<u32>, String> {
    let ip = resolve_v4(host.trim())?;
    unsafe {
        let h = IcmpCreateFile();
        if h == INVALID_HANDLE_VALUE {
            return Err("ICMP açılamadı".into());
        }
        let data = *b"pcmonitor-ping-00000000000000000";
        let mut reply = vec![0u8; size_of::<ICMP_ECHO_REPLY>() + data.len() + 8 + 32];
        let n = IcmpSendEcho(
            h,
            u32::from_ne_bytes(ip.octets()),
            data.as_ptr() as *const _,
            data.len() as u16,
            std::ptr::null(),
            reply.as_mut_ptr() as *mut _,
            reply.len() as u32,
            timeout_ms,
        );
        IcmpCloseHandle(h);
        if n == 0 {
            return Ok(None);
        }
        let r = &*(reply.as_ptr() as *const ICMP_ECHO_REPLY);
        // IP_SUCCESS = 0; anything else (unreachable, TTL expired) counts as no answer.
        Ok((r.Status == 0).then_some(r.RoundTripTime))
    }
}

pub fn snapshot(ping_host: &str, wifi_details: bool, game: Option<(String, Vec<u32>, Vec<crate::bridge::NetApp>)>) -> NetSnapshot {
    let adapters = adapters();
    let (ping_ms, ping_error) = if ping_host.trim().is_empty() {
        (None, None)
    } else {
        match ping(ping_host, 1000) {
            Ok(ms) => (ms, None),
            Err(e) => (None, Some(e)),
        }
    };
    let wifi = adapters.iter().any(|a| a.connected && a.kind == "wifi").then(|| wifi(wifi_details)).flatten();
    let game = game.and_then(|(name, pids, apps)| game_server(&name, &pids, &apps));
    NetSnapshot { adapters, ping_host: ping_host.trim().to_string(), ping_ms, ping_error, wifi, game }
}

// ---------- Wi-Fi ----------

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct WifiInfo {
    pub adapter: String,
    /// Network name; None when not asked for, or withheld (location permission off).
    pub ssid: Option<String>,
    /// Windows' 0–100 signal quality.
    pub signal: Option<u32>,
    pub rssi_dbm: Option<i32>,
    pub channel: Option<u32>,
    /// "2.4 GHz" | "5 GHz" | "6 GHz"
    pub band: Option<String>,
    /// "Wi-Fi 6 (802.11ax)" etc.
    pub standard: Option<String>,
    pub rx_mbps: Option<f64>,
    pub tx_mbps: Option<f64>,
    /// Windows refused the connection details: location access is off for desktop apps.
    pub location_blocked: bool,
}

/// 802.11 PHY type → marketing name (pure; unit-tested).
pub fn wifi_standard(phy: i32) -> Option<&'static str> {
    Some(match phy {
        4 => "802.11a",
        5 => "802.11b",
        6 => "802.11g",
        7 => "Wi-Fi 4 (802.11n)",
        8 => "Wi-Fi 5 (802.11ac)",
        10 => "Wi-Fi 6 (802.11ax)",
        11 => "Wi-Fi 7 (802.11be)",
        _ => return None,
    })
}

/// Band from the centre frequency in kHz, or failing that from the channel (pure; unit-tested).
pub fn wifi_band(freq_khz: Option<u32>, channel: Option<u32>) -> Option<&'static str> {
    if let Some(f) = freq_khz.filter(|f| *f > 0) {
        return Some(match f / 1000 {
            0..=3000 => "2.4 GHz",
            3001..=5924 => "5 GHz",
            _ => "6 GHz",
        });
    }
    match channel? {
        1..=14 => Some("2.4 GHz"),
        32..=177 => Some("5 GHz"),
        _ => None,
    }
}

/// The connected Wi-Fi adapter's link; None when no Wi-Fi is connected. `details` adds the
/// network name, standard and link rates, which Windows guards with the location permission:
/// asking for them can bring up its location prompt, so it is done only on the user's request.
pub fn wifi(details: bool) -> Option<WifiInfo> {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::NetworkManagement::WiFi::*;
    unsafe {
        let mut h: HANDLE = std::ptr::null_mut();
        let mut ver = 0u32;
        if WlanOpenHandle(2, std::ptr::null(), &mut ver, &mut h) != 0 {
            return None;
        }
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let mut out = None;
        if WlanEnumInterfaces(h, std::ptr::null(), &mut list) == 0 && !list.is_null() {
            let n = (*list).dwNumberOfItems as usize;
            let first = (*list).InterfaceInfo.as_ptr();
            for i in 0..n {
                let info = &*first.add(i);
                if info.isState != wlan_interface_state_connected {
                    continue;
                }
                let guid = info.InterfaceGuid;
                let mut w = WifiInfo { adapter: wstr(&info.strInterfaceDescription), ..Default::default() };
                let query = |op: WLAN_INTF_OPCODE| -> Result<*mut core::ffi::c_void, u32> {
                    let mut size = 0u32;
                    let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
                    let mut kind = 0;
                    match WlanQueryInterface(h, &guid, op, std::ptr::null(), &mut size, &mut data, &mut kind) {
                        0 if !data.is_null() => Ok(data),
                        0 => Err(0),
                        e => Err(e),
                    }
                };
                let mut ssid_raw = None;
                match if details { query(wlan_intf_opcode_current_connection) } else { Err(0) } {
                    Ok(p) => {
                        let c = &*(p as *const WLAN_CONNECTION_ATTRIBUTES);
                        let a = &c.wlanAssociationAttributes;
                        let len = (a.dot11Ssid.uSSIDLength as usize).min(32);
                        if len > 0 {
                            w.ssid = Some(String::from_utf8_lossy(&a.dot11Ssid.ucSSID[..len]).into_owned());
                            ssid_raw = Some(a.dot11Ssid);
                        }
                        w.signal = Some(a.wlanSignalQuality.min(100));
                        w.standard = wifi_standard(a.dot11PhyType).map(String::from);
                        w.rx_mbps = (a.ulRxRate > 0).then(|| a.ulRxRate as f64 / 1000.0);
                        w.tx_mbps = (a.ulTxRate > 0).then(|| a.ulTxRate as f64 / 1000.0);
                        WlanFreeMemory(p);
                    }
                    Err(5) => w.location_blocked = true, // ERROR_ACCESS_DENIED
                    Err(_) => {}
                }
                if let Ok(p) = query(wlan_intf_opcode_channel_number) {
                    w.channel = Some(*(p as *const u32)).filter(|c| *c > 0);
                    WlanFreeMemory(p);
                }
                if let Ok(p) = query(wlan_intf_opcode_rssi) {
                    w.rssi_dbm = Some(*(p as *const i32)).filter(|r| *r < 0);
                    WlanFreeMemory(p);
                }
                // Centre frequency from the BSS entry of the connected network (tells 6 GHz apart).
                let mut freq = None;
                if let Some(ssid) = ssid_raw {
                    let mut bss: *mut WLAN_BSS_LIST = std::ptr::null_mut();
                    if WlanGetNetworkBssList(h, &guid, &ssid, dot11_BSS_type_infrastructure, 0, std::ptr::null(), &mut bss) == 0 && !bss.is_null() {
                        let m = (*bss).dwNumberOfItems as usize;
                        let e0 = (*bss).wlanBssEntries.as_ptr();
                        // Strongest entry of that network: the one we are on, in practice.
                        freq = (0..m).map(|k| &*e0.add(k)).max_by_key(|e| e.lRssi).map(|e| e.ulChCenterFrequency);
                        WlanFreeMemory(bss as *const _);
                    }
                }
                w.band = wifi_band(freq, w.channel).map(String::from);
                // Windows' own mapping: -100 dBm → 0 %, -50 dBm and above → 100 %.
                if w.signal.is_none() {
                    w.signal = w.rssi_dbm.map(|r| (2 * (r + 100)).clamp(0, 100) as u32);
                }
                out = Some(w);
                break;
            }
            WlanFreeMemory(list as *const _);
        }
        WlanCloseHandle(h, std::ptr::null());
        out
    }
}

// ---------- Game server ----------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GameNet {
    pub game: String,
    pub process: String,
    pub remote: String,
    pub port: u16,
    pub proto: String,
    pub rx_bps: f64,
    pub tx_bps: f64,
    /// ICMP round trip; many game servers do not answer ping, then None.
    pub ping_ms: Option<u32>,
}

/// The running game's busiest internet endpoint, from the bridge's per-app traffic.
pub fn game_server(game: &str, pids: &[u32], apps: &[crate::bridge::NetApp]) -> Option<GameNet> {
    let a = apps
        .iter()
        .filter(|a| pids.contains(&a.pid) && a.remote.is_some())
        .max_by(|x, y| (x.rx_bps + x.tx_bps).partial_cmp(&(y.rx_bps + y.tx_bps)).unwrap_or(std::cmp::Ordering::Equal))?;
    let remote = a.remote.clone()?;
    let ping_ms = remote.parse::<Ipv4Addr>().ok().and_then(|_| ping(&remote, 800).ok().flatten());
    Some(GameNet {
        game: game.to_string(),
        process: a.name.clone(),
        remote,
        port: a.remote_port,
        proto: a.proto.clone().unwrap_or_default(),
        rx_bps: a.rx_bps,
        tx_bps: a.tx_bps,
        ping_ms,
    })
}
