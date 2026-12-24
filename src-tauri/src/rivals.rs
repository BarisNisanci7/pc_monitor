//! Other programs that drive the same lights or fans. While one runs the user is told that the
//! two will overwrite each other; when one closes, our lighting is sent again.

use crate::state::ProcSnap;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

struct Known {
    exe: &'static str,
    /// Must be part of the path when the file name alone could be something else.
    path: &'static str,
    name: &'static str,
    lights: bool,
    fans: bool,
}

const fn known(exe: &'static str, name: &'static str, lights: bool, fans: bool) -> Known {
    Known { exe, path: "", name, lights, fans }
}

const KNOWN: [Known; 11] = [
    // Shares its file name with the GNU compiler.
    Known { exe: "gcc.exe", path: "gigabyte", name: "Gigabyte Control Center", lights: true, fans: true },
    known("rgbfusion.exe", "RGB Fusion", true, false),
    known("msi center.exe", "MSI Center", true, true),
    known("armourycrate.exe", "Armoury Crate", true, true),
    known("controlcenter.exe", "Control Center", true, true),
    known("openrgb.exe", "OpenRGB", true, false),
    known("signalrgb.exe", "SignalRGB", true, false),
    known("icue.exe", "Corsair iCUE", true, false),
    known("fancontrol.exe", "FanControl", false, true),
    known("argusmonitor.exe", "Argus Monitor", false, true),
    known("speedfan.exe", "SpeedFan", false, true),
];

/// Background helpers of the programs above. They run all the time, so they are not worth a
/// warning, but the lights are sent again when one stops.
const HELPERS: [&str; 3] = ["lightingservice.exe", "ledkeeper.exe", "ledkeeper2.exe"];

fn find(name: &str, exe: Option<&Path>) -> Option<&'static Known> {
    let name = name.to_ascii_lowercase();
    let k = KNOWN.iter().find(|k| k.exe == name)?;
    let here = k.path.is_empty() || exe.is_none_or(|p| p.to_string_lossy().to_ascii_lowercase().contains(k.path));
    here.then_some(k)
}

fn drives_lights(p: &ProcSnap) -> bool {
    find(&p.name, p.exe.as_deref()).is_some_and(|k| k.lights) || HELPERS.contains(&p.name.to_ascii_lowercase().as_str())
}

/// Ticks after such a program closed at which the lighting is sent once more: helpers it
/// leaves behind for a moment may still write.
const SECOND_TRY: u8 = 4;

/// Notices when another lighting program closes, so ours can be applied again.
#[derive(Default)]
pub struct LightWatch {
    running: HashSet<u32>,
    again_in: u8,
}

impl LightWatch {
    /// Once a tick; true when the lighting should be sent again.
    pub fn feed(&mut self, procs: &[ProcSnap]) -> bool {
        let now: HashSet<u32> = procs.iter().filter(|p| drives_lights(p)).map(|p| p.pid).collect();
        let closed = self.running.iter().any(|pid| !now.contains(pid));
        self.running = now;
        if closed {
            self.again_in = SECOND_TRY;
            return true;
        }
        if self.again_in > 0 {
            self.again_in -= 1;
            return self.again_in == 0;
        }
        false
    }
}

/// A running program that changes something PC Monitor is changing too.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rival {
    /// Executable name; what "do not warn about this one" is stored by.
    pub id: String,
    pub name: String,
    pub lights: bool,
    pub fans: bool,
}

/// What the banner shows, and what the user closed until the program is started again.
#[derive(Default)]
pub struct Conflicts {
    shown: Vec<Rival>,
    closed: HashSet<String>,
}

impl Conflicts {
    /// `lights` / `fans`: whether PC Monitor itself drives them now. True when the list changed.
    pub fn feed(&mut self, procs: &[ProcSnap], lights: bool, fans: bool, ignored: &[String]) -> bool {
        let running: Vec<&'static Known> = KNOWN.iter().filter(|k| procs.iter().any(|p| find(&p.name, p.exe.as_deref()).is_some_and(|f| f.exe == k.exe))).collect();
        self.closed.retain(|id| running.iter().any(|k| k.exe == id));
        let now: Vec<Rival> = running
            .iter()
            .map(|k| Rival { id: k.exe.into(), name: k.name.into(), lights: k.lights && lights, fans: k.fans && fans })
            .filter(|r| (r.lights || r.fans) && !self.closed.contains(&r.id) && !ignored.contains(&r.id))
            .collect();
        let changed = now != self.shown;
        self.shown = now;
        changed
    }

    pub fn view(&self) -> Vec<Rival> {
        self.shown.clone()
    }

    pub fn close(&mut self, id: &str) {
        self.closed.insert(id.to_string());
        self.shown.retain(|r| r.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, name: &str, exe: &str) -> ProcSnap {
        ProcSnap { pid, name: name.into(), exe: Some(exe.into()), cpu: 0.0, mem_mb: 0.0, start_time: 0 }
    }

    fn gcc() -> ProcSnap {
        p(1, "GCC.exe", r"C:\Program Files\GIGABYTE\Control Center\GCC.exe")
    }

    #[test]
    fn lights_are_sent_again_after_another_lighting_program_closes() {
        let compiler = p(2, "gcc.exe", r"C:\mingw64\bin\gcc.exe");
        let mut w = LightWatch::default();
        assert!(!w.feed(&[gcc(), compiler]));
        // The compiler closing means nothing; Control Center closing does, now and once more shortly after.
        assert!(!w.feed(&[gcc()]));
        assert!(w.feed(&[]));
        let later: Vec<bool> = (0..10).map(|_| w.feed(&[])).collect();
        assert_eq!(later.iter().position(|x| *x), Some(SECOND_TRY as usize - 1));
        assert_eq!(later.iter().filter(|x| **x).count(), 1);
    }

    #[test]
    fn warns_only_about_what_both_programs_drive() {
        let mut c = Conflicts::default();
        let fan = p(3, "FanControl.exe", r"C:\Tools\FanControl.exe");
        assert!(!c.feed(&[gcc(), fan.clone()], false, false, &[]), "we drive nothing");
        assert!(c.feed(&[gcc(), fan.clone()], true, false, &[]));
        assert_eq!(c.view().len(), 1);
        assert!(c.view()[0].lights && !c.view()[0].fans);
        assert!(!c.feed(&[gcc(), fan.clone()], true, false, &[]), "nothing new");
        // Closed by the user: quiet until the program is started again.
        c.close("gcc.exe");
        assert!(!c.feed(&[gcc()], true, false, &[]));
        c.feed(&[], true, false, &[]);
        assert!(c.feed(&[gcc()], true, false, &[]));
        // Ignored for good.
        assert!(c.feed(&[gcc()], true, true, &["gcc.exe".to_string()]));
        assert!(c.view().is_empty());
    }
}
