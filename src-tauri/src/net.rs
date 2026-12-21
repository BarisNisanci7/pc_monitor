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

pub fn snapshot(ping_host: &str) -> NetSnapshot {
    let adapters = adapters();
    let (ping_ms, ping_error) = if ping_host.trim().is_empty() {
        (None, None)
    } else {
        match ping(ping_host, 1000) {
            Ok(ms) => (ms, None),
            Err(e) => (None, Some(e)),
        }
    };
    NetSnapshot { adapters, ping_host: ping_host.trim().to_string(), ping_ms, ping_error }
}
