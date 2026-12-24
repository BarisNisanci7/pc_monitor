//! GPU telemetry: NVML for NVIDIA, Windows performance counters (PDH) for everything else.

use crate::hardware::GpuInfo;
use crate::util::{from_wide, wide};
use nvml_wrapper::enum_wrappers::device::{Clock, PerformanceState, TemperatureSensor};
use nvml_wrapper::Nvml;
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
};

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct GpuSample {
    pub name: String,
    pub usage: Option<f32>,
    pub mem_used_mb: Option<f32>,
    pub mem_total_mb: Option<f32>,
    pub temp_c: Option<f32>,
    pub hotspot_c: Option<f32>,
    pub power_w: Option<f32>,
    pub fan_pct: Option<f32>,
    pub fan_rpm: Option<f32>,
    pub core_clock_mhz: Option<f32>,
    pub mem_clock_mhz: Option<f32>,
}

struct PdhGpu {
    query: *mut c_void,
    engine: *mut c_void,
    memory: *mut c_void,
}

impl PdhGpu {
    fn new() -> Option<Self> {
        unsafe {
            let mut query: *mut c_void = std::ptr::null_mut();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query as *mut _ as *mut _) != 0 {
                return None;
            }
            let mut engine: *mut c_void = std::ptr::null_mut();
            let mut memory: *mut c_void = std::ptr::null_mut();
            let e = wide(r"\GPU Engine(*)\Utilization Percentage");
            let m = wide(r"\GPU Adapter Memory(*)\Dedicated Usage");
            let ok_e = PdhAddEnglishCounterW(query as _, e.as_ptr(), 0, &mut engine as *mut _ as *mut _) == 0;
            let ok_m = PdhAddEnglishCounterW(query as _, m.as_ptr(), 0, &mut memory as *mut _ as *mut _) == 0;
            if !ok_e && !ok_m {
                PdhCloseQuery(query as _);
                return None;
            }
            PdhCollectQueryData(query as _);
            Some(Self {
                query,
                engine: if ok_e { engine } else { std::ptr::null_mut() },
                memory: if ok_m { memory } else { std::ptr::null_mut() },
            })
        }
    }

    fn read_array(counter: *mut c_void) -> Vec<(String, f64)> {
        let mut out = Vec::new();
        if counter.is_null() {
            return out;
        }
        unsafe {
            let mut size: u32 = 0;
            let mut count: u32 = 0;
            PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
            if size == 0 {
                return out;
            }
            // u64 backing store keeps the item array aligned.
            let mut buf = vec![0u64; (size as usize + 7) / 8 + 1];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(counter as _, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
                return out;
            }
            for i in 0..count as usize {
                let item = &*items.add(i);
                if item.FmtValue.CStatus != 0 && item.FmtValue.CStatus != 1 {
                    continue;
                }
                let mut len = 0;
                while *item.szName.add(len) != 0 {
                    len += 1;
                }
                let name = from_wide(std::slice::from_raw_parts(item.szName, len));
                out.push((name, item.FmtValue.Anonymous.doubleValue));
            }
        }
        out
    }

    /// Returns (utilization %, dedicated memory MB).
    fn sample(&mut self) -> (Option<f32>, Option<f32>) {
        unsafe {
            if PdhCollectQueryData(self.query as _) != 0 {
                return (None, None);
            }
        }
        // Instances look like "pid_1234_luid_0x..._phys_0_eng_0_engtype_3D": sum per engine type,
        // the busiest engine type is "the" GPU load (same as Task Manager).
        let mut per_type: HashMap<String, f64> = HashMap::new();
        for (name, v) in Self::read_array(self.engine) {
            let ty = name.rsplit("engtype_").next().unwrap_or("").to_string();
            *per_type.entry(ty).or_insert(0.0) += v;
        }
        let usage = per_type.values().cloned().fold(None, |a: Option<f64>, v| Some(a.map_or(v, |x| x.max(v))));
        let mem = Self::read_array(self.memory)
            .into_iter()
            .map(|(_, v)| v)
            .fold(None, |a: Option<f64>, v| Some(a.map_or(v, |x| x.max(v))));
        (
            usage.map(|u| u.clamp(0.0, 100.0) as f32),
            mem.map(|b| (b / 1024.0 / 1024.0) as f32),
        )
    }
}

impl Drop for PdhGpu {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query as _);
        }
    }
}

/// ACPI thermal zones via performance counters. Needs no admin rights, so it is the
/// CPU temperature source while the sensor bridge is not running. On laptops the zone
/// is the EC's CPU sensor; some desktop boards expose a dummy zone with a fixed value,
/// which is ignored until its reading has been seen to change.
pub struct ThermalZones {
    query: *mut c_void,
    counter: *mut c_void,
    /// true = counter is in tenths of a kelvin, false = whole kelvin
    tenths: bool,
    /// zone name -> (first reading, has it ever changed)
    seen: HashMap<String, (f32, bool)>,
}

impl ThermalZones {
    pub fn new() -> Option<Self> {
        unsafe {
            let mut query: *mut c_void = std::ptr::null_mut();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query as *mut _ as *mut _) != 0 {
                return None;
            }
            let mut counter: *mut c_void = std::ptr::null_mut();
            let hi = wide(r"\Thermal Zone Information(*)\High Precision Temperature");
            let lo = wide(r"\Thermal Zone Information(*)\Temperature");
            let tenths = PdhAddEnglishCounterW(query as _, hi.as_ptr(), 0, &mut counter as *mut _ as *mut _) == 0;
            if !tenths && PdhAddEnglishCounterW(query as _, lo.as_ptr(), 0, &mut counter as *mut _ as *mut _) != 0 {
                PdhCloseQuery(query as _);
                return None;
            }
            PdhCollectQueryData(query as _);
            Some(Self { query, counter, tenths, seen: HashMap::new() })
        }
    }

    /// Hottest trusted zone in °C.
    pub fn sample(&mut self) -> Option<f32> {
        unsafe {
            if PdhCollectQueryData(self.query as _) != 0 {
                return None;
            }
        }
        let mut best: Option<f32> = None;
        for (name, v) in PdhGpu::read_array(self.counter) {
            let c = (if self.tenths { v / 10.0 } else { v } - 273.15) as f32;
            if !(1.0..125.0).contains(&c) {
                continue;
            }
            // 27.8 °C and 29.8 °C are the fixed readings of the usual dummy desktop zones:
            // those must move before they count. Anything else is trusted right away.
            let dummy = (c - 27.85).abs() < 0.15 || (c - 29.85).abs() < 0.15;
            let e = self.seen.entry(name).or_insert((c, !dummy));
            if (c - e.0).abs() >= 0.05 {
                e.1 = true;
            }
            if e.1 {
                best = Some(best.map_or(c, |b| b.max(c)));
            }
        }
        best
    }
}

impl Drop for ThermalZones {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query as _);
        }
    }
}

pub struct GpuReader {
    nvml: Option<Nvml>,
    pdh: Option<PdhGpu>,
    name: String,
    total_mb: Option<f32>,
}

/// How a card talks to the board, as the driver of an NVIDIA card tells it.
pub struct CardLink {
    pub name: String,
    pub now: (u32, u32),
    /// The fastest generation that card and board can do together.
    pub system_gen: u32,
    /// The best seen under load since the app started.
    pub loaded: Option<(u32, u32)>,
}

/// The link of the first card slows down when idle, so its speed is noted under real load.
static LOADED: Mutex<Loaded> = Mutex::new(Loaded { best: (0, 0), top: 0, seconds: 0 });
const BUSY_PCT: f32 = 60.0;
/// Seconds of load before a slow link counts as one; it takes a moment to speed up.
const SETTLED: u32 = 20;

struct Loaded {
    best: (u32, u32),
    /// The fastest generation it can reach here.
    top: u32,
    seconds: u32,
}

impl Loaded {
    fn feed(&mut self, link: (u32, u32), top: u32) {
        self.best = (self.best.0.max(link.0), self.best.1.max(link.1));
        self.top = top;
        self.seconds += 1;
    }

    /// The best that was seen, once there is enough to say so.
    fn best(&self) -> Option<(u32, u32)> {
        let fast = self.top > 0 && self.best.0 >= self.top;
        (fast || self.seconds > SETTLED).then_some(self.best)
    }
}

fn note_link(dev: &nvml_wrapper::Device, usage: Option<f32>) {
    // A video on the desktop also shows a high usage, at a power state where the link stays slow.
    let full_power = || matches!(dev.performance_state(), Ok(PerformanceState::Zero | PerformanceState::One | PerformanceState::Two));
    let mut loaded = LOADED.lock().unwrap();
    // At its best already: nothing more to learn.
    if usage.is_none_or(|u| u < BUSY_PCT) || (loaded.top > 0 && loaded.best.0 >= loaded.top) || !full_power() {
        return;
    }
    if let (Ok(gen), Ok(width), Ok(top)) = (dev.current_pcie_link_gen(), dev.current_pcie_link_width(), dev.max_pcie_link_gen()) {
        loaded.feed((gen, width), top);
    }
}

pub fn links() -> Vec<CardLink> {
    let Ok(nvml) = Nvml::init() else { return Vec::new() };
    (0..nvml.device_count().unwrap_or(0))
        .filter_map(|i| {
            let dev = nvml.device_by_index(i).ok()?;
            Some(CardLink {
                name: dev.name().ok()?,
                now: (dev.current_pcie_link_gen().ok()?, dev.current_pcie_link_width().ok()?),
                system_gen: dev.max_pcie_link_gen().ok()?,
                loaded: if i == 0 { LOADED.lock().unwrap().best() } else { None },
            })
        })
        .collect()
}

/// True when NVML loads and reports at least one device.
pub fn nvml_available() -> bool {
    Nvml::init().ok().and_then(|n| n.device_count().ok()).map(|c| c > 0).unwrap_or(false)
}

impl GpuReader {
    pub fn new(gpus: &[GpuInfo]) -> Self {
        let force_pdh = std::env::var("PCM_FORCE_PDH").is_ok();
        let nvml = if force_pdh {
            None
        } else {
            Nvml::init().ok().filter(|n| n.device_count().map(|c| c > 0).unwrap_or(false))
        };
        let pdh = if nvml.is_none() { PdhGpu::new() } else { None };
        let primary = gpus.first();
        Self {
            nvml,
            pdh,
            name: primary.map(|g| g.name.clone()).unwrap_or_default(),
            total_mb: primary.and_then(|g| g.vram_mb).map(|v| v as f32),
        }
    }

    pub fn sample(&mut self) -> Option<GpuSample> {
        if let Some(nvml) = &self.nvml {
            if let Ok(dev) = nvml.device_by_index(0) {
                let mem = dev.memory_info().ok();
                let usage = dev.utilization_rates().ok().map(|u| u.gpu as f32);
                note_link(&dev, usage);
                return Some(GpuSample {
                    name: dev.name().unwrap_or_else(|_| self.name.clone()),
                    usage,
                    mem_used_mb: mem.as_ref().map(|m| m.used as f32 / 1048576.0),
                    mem_total_mb: mem.as_ref().map(|m| m.total as f32 / 1048576.0),
                    temp_c: dev.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32),
                    hotspot_c: None,
                    power_w: dev.power_usage().ok().map(|mw| mw as f32 / 1000.0),
                    fan_pct: dev.fan_speed(0).ok().map(|f| f as f32),
                    fan_rpm: None,
                    core_clock_mhz: dev.clock_info(Clock::Graphics).ok().map(|c| c as f32),
                    mem_clock_mhz: dev.clock_info(Clock::Memory).ok().map(|c| c as f32),
                });
            }
        }
        if let Some(pdh) = &mut self.pdh {
            let (usage, mem) = pdh.sample();
            if self.name.is_empty() && usage.is_none() {
                return None;
            }
            return Some(GpuSample {
                name: self.name.clone(),
                usage,
                mem_used_mb: mem,
                mem_total_mb: self.total_mb,
                ..Default::default()
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_called_slow_only_after_a_while_under_load() {
        let mut l = Loaded { best: (0, 0), top: 0, seconds: 0 };
        assert_eq!(l.best(), None);
        l.feed((1, 16), 5);
        assert_eq!(l.best(), None, "still speeding up");
        for _ in 0..SETTLED {
            l.feed((3, 16), 5);
        }
        l.feed((2, 16), 5);
        assert_eq!(l.best(), Some((3, 16)));
        // At full speed there is nothing to wait for.
        let mut l = Loaded { best: (0, 0), top: 0, seconds: 0 };
        l.feed((5, 16), 5);
        assert_eq!(l.best(), Some((5, 16)));
    }
}
