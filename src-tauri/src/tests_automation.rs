//! Drives the fan-preset / lighting / alert automation against a scripted helper that
//! reports two fans and an RGB keyboard and records every command it receives.

use crate::automation::Automation;
use crate::bridge::{FanControl, Poll, Sensor};
use crate::fantest::{Kind, Outcome};
use crate::state::{AppState, FanCurve, RgbConfig, Settings};
use crate::{bridge, hardware};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FAKE_BRIDGE: &str = r#"
import net from 'node:net';
import fs from 'node:fs';
const a = process.argv;
const log = a[2];
const port = +a[a.indexOf('--connect') + 1];
const token = a[a.indexOf('--token') + 1];
const s = net.connect(port, '127.0.0.1');
let buf = '';
const state = {
  sensors: [], fps: [], fpsAvailable: false, ecBackend: 'uniwill', ecEnabled: true,
  controls: [
    { id: 'ec/fan1', hardware: 'EC', name: 'CPU Fan', percent: 30, rpm: 2000, mode: 'auto', backend: 'uniwill' },
    { id: 'ec/fan2', hardware: 'EC', name: 'GPU Fan', percent: 30, rpm: 2000, mode: 'auto', backend: 'uniwill' },
  ],
  rgb: { supported: true, kind: 'uniwill-1zone', maxBrightness: 4, r: 255, g: 255, b: 255, brightness: 2, rainbow: false },
};
s.on('connect', () => s.write('hello ' + token + ' 1\n'));
s.on('data', (d) => {
  buf += d;
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, i).trim();
    buf = buf.slice(i + 1);
    if (line === 'poll') s.write(JSON.stringify(state) + '\n');
    else if (line === 'quit') { s.end(); process.exit(0); }
    else if (line.startsWith('rgb ') && fs.existsSync(log + '.fail')) { fs.unlinkSync(log + '.fail'); s.write(JSON.stringify({ ok: false, error: 'busy' }) + '\n'); }
    else { fs.appendFileSync(log, line + '\n'); s.write(JSON.stringify({ ok: true }) + '\n'); }
  }
});
s.on('close', () => process.exit(0));
"#;

/// A folder, the file the scripted helper records commands in, and an app state connected to it.
fn connected(name: &str) -> (PathBuf, PathBuf, AppState) {
    let root = std::env::temp_dir().join(format!("pcm-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let log = root.join("commands.log");
    let script = root.join("fake.mjs");
    fs::write(&script, FAKE_BRIDGE).unwrap();
    let cmd = root.join("fake.cmd");
    fs::write(&cmd, format!("@node \"{}\" \"{}\" %*\r\n", script.display(), log.display())).unwrap();

    let bridge = bridge::Bridge::new();
    let state = AppState {
        lighting: crate::fade::Lighting::new(bridge.clone()),
        hardware: hardware::detect(),
        data_dir: root.join("data"),
        bridge_exe: None,
        settings: Mutex::new(Settings::default()),
        history: Mutex::new(VecDeque::new()),
        bridge,
        games: Mutex::new(vec![]),
        optimizer: Mutex::new(Default::default()),
        fan_curves: Mutex::new(vec![]),
        benchmark: Mutex::new(None),
        procs: Mutex::new(vec![]),
        overlay_size: Mutex::new((320.0, 200.0)),
        load_problems: Default::default(),
        cooling: Default::default(),
        whea: Default::default(),
        new_apps: Default::default(),
        conflicts: Default::default(),
        guard: Default::default(),
        fan_test: Default::default(),
        turbo: Default::default(),
        brightness: Default::default(),
    };
    state.bridge.start(Some(cmd), false, false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !state.bridge.is_running() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(state.bridge.is_running(), "fake bridge did not connect: {:?}", state.bridge.state().message);
    (root, log, state)
}

#[test]
fn automation_drives_fans_and_lighting_through_the_bridge() {
    let (root, log, state) = connected("automation");
    let mut auto = Automation::default();
    let mut toasts: Vec<String> = Vec::new();
    // One automation tick with the given temperatures; returns the commands the helper received.
    let mut step = |cpu: f32, gpu: f32, game: bool| -> Vec<String> {
        let poll = state.bridge.poll().expect("poll");
        let mut notify = |_title: &str, b: String| toasts.push(b);
        auto.tick(&mut notify, &state, Some(&poll), Some(cpu), Some(gpu), game.then_some("g1"));
        std::thread::sleep(Duration::from_millis(80));
        let all = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::write(&log, "");
        all.lines().map(|l| l.to_string()).collect()
    };

    // auto: fans are only handed back, never driven.
    assert_eq!(step(50.0, 50.0, false), ["auto ec/fan1", "auto ec/fan2"]);
    assert!(step(90.0, 90.0, false).is_empty());

    // balanced: each fan follows its own component.
    state.settings.lock().unwrap().fan_preset = "balanced".into();
    assert_eq!(step(65.0, 40.0, false), ["auto ec/fan1", "auto ec/fan2", "set ec/fan1 55", "set ec/fan2 30"]);
    // A small drop stays inside the hysteresis band; a spike moves the fan one bounded step
    // (the curve reads the mean of recent ticks: 65, 63, 85 -> 71 C -> 67 %, ramped 55 -> 61).
    assert!(step(63.0, 40.0, false).is_empty());
    assert_eq!(step(85.0, 40.0, false), ["set ec/fan1 61"]);
    assert_eq!(step(85.0, 40.0, false), ["set ec/fan1 67"]);

    // A game session swaps in its own preset and hands back afterwards.
    state.settings.lock().unwrap().game_fan_preset = "max".into();
    assert_eq!(step(60.0, 60.0, true), ["set ec/fan1 100", "set ec/fan2 100"]);
    assert_eq!(step(60.0, 60.0, false), ["set ec/fan1 48", "set ec/fan2 48"]);

    // Lighting: sent once, re-sent only when it changes.
    state.settings.lock().unwrap().fan_preset = "auto".into();
    step(50.0, 50.0, false);
    state.settings.lock().unwrap().rgb = Some(RgbConfig { mode: "static".into(), r: 0, g: 200, b: 255, brightness: 3, temp_stops: None, speed: 3 });
    assert_eq!(step(50.0, 50.0, false), ["rgb 0 200 255 3 0"]);
    assert!(step(50.0, 50.0, false).is_empty());
    state.settings.lock().unwrap().rgb.as_mut().unwrap().mode = "off".into();
    assert_eq!(step(50.0, 50.0, false), ["rgb 0 200 255 0 0"]);

    // Temperature mode glides from the colour on screen to the new one in many small steps.
    let stop = |temp_c: f32, r: u8, g: u8, b: u8| crate::state::TempStop { temp_c, r, g, b };
    state.settings.lock().unwrap().rgb = Some(RgbConfig {
        mode: "temperature".into(),
        r: 0,
        g: 200,
        b: 255,
        brightness: 3,
        temp_stops: Some(vec![stop(40.0, 0, 255, 0), stop(80.0, 255, 0, 0)]),
        speed: 3,
    });
    // The lighting follows a smoothed temperature: a few ticks bring it from 50 to under 40 C.
    for _ in 0..8 {
        step(30.0, 30.0, false);
    }
    std::thread::sleep(Duration::from_millis(crate::fade::GLIDE_SETTLE_MS + 400));
    let faded = step(30.0, 30.0, false);
    assert!(faded.len() >= 10, "expected a gradual fade, got {faded:?}");
    assert_eq!(faded.last().map(String::as_str), Some("rgb 0 255 0 3 0"));
    assert!(faded.iter().any(|c| c.starts_with("rgb 0 2") && c != "rgb 0 255 0 3 0"), "intermediate colours: {faded:?}");
    // A fixed colour chosen mid-fade wins: nothing from the fade arrives after it.
    step(90.0, 90.0, false);
    state.settings.lock().unwrap().rgb.as_mut().unwrap().mode = "static".into();
    assert_eq!(step(90.0, 90.0, false).last().map(String::as_str), Some("rgb 0 200 255 3 0"));
    std::thread::sleep(Duration::from_millis(400));
    assert!(step(90.0, 90.0, false).is_empty());

    // A game's own look: its fan preset beats the general in-game one, its lights replace the usual ones.
    state.settings.lock().unwrap().game_looks.insert(
        "g1".into(),
        crate::state::GameLook {
            fan_preset: "silent".into(),
            rgb: Some(RgbConfig { mode: "static".into(), r: 255, g: 0, b: 0, brightness: 2, temp_stops: None, speed: 3 }),
        },
    );
    let in_game = step(60.0, 60.0, true);
    assert!(in_game.contains(&"rgb 255 0 0 2 0".to_string()), "{in_game:?}");
    assert!(in_game.iter().any(|c| c.starts_with("set ec/fan1 ")) && !in_game.iter().any(|c| c.ends_with(" 100")), "silent, not max: {in_game:?}");
    let after = step(60.0, 60.0, false);
    assert!(after.contains(&"rgb 0 200 255 3 0".to_string()), "usual lighting back: {after:?}");
    state.settings.lock().unwrap().game_looks.clear();

    // Schedule: inside the off hours the lights go off, and come back when the hours end.
    let now = crate::lightsched::minute_of_day();
    let hhmm = |m: u32| format!("{:02}:{:02}", (m / 60) % 24, m % 60);
    state.settings.lock().unwrap().light_schedule = crate::lightsched::LightSchedule {
        hours_enabled: true,
        off_from: hhmm((now + 24 * 60 - 1) % (24 * 60)),
        off_to: hhmm((now + 3) % (24 * 60)),
        ..Default::default()
    };
    assert_eq!(step(50.0, 50.0, false), ["rgb 0 200 255 0 0"]);
    assert!(step(50.0, 50.0, false).is_empty());
    state.settings.lock().unwrap().light_schedule.hours_enabled = false;
    assert_eq!(step(50.0, 50.0, false), ["rgb 0 200 255 3 0"]);

    // Breathing keeps going on its own, dimming to a few percent and back.
    state.settings.lock().unwrap().rgb.as_mut().unwrap().mode = "breathing".into();
    step(50.0, 50.0, false);
    std::thread::sleep(Duration::from_millis(crate::fade::BREATH_MS * 2 + 600));
    let breaths = step(50.0, 50.0, false);
    let blue = |c: &String| c.split(' ').nth(3).and_then(|v| v.parse::<u32>().ok()).unwrap_or(999);
    assert!(breaths.len() >= 20, "expected a steady stream, got {}", breaths.len());
    assert!(breaths.iter().any(|c| blue(c) <= 20) && breaths.iter().any(|c| blue(c) >= 240), "dim and bright: {breaths:?}");
    // One refused command (another program is using the lights) must not end it for good.
    fs::write(root.join("commands.log.fail"), "").unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(!root.join("commands.log.fail").exists(), "the refusal was used up");
    step(50.0, 50.0, false);
    std::thread::sleep(Duration::from_millis(1000));
    let again = step(50.0, 50.0, false);
    assert!(again.len() >= 5, "breathing goes on after an error, got {again:?}");
    // At full speed a whole breath takes two seconds, so both ends show up within that time.
    state.settings.lock().unwrap().rgb.as_mut().unwrap().speed = 5;
    step(50.0, 50.0, false);
    std::thread::sleep(Duration::from_millis(2300));
    let quick = step(50.0, 50.0, false);
    assert!(quick.iter().any(|c| blue(c) <= 20) && quick.iter().any(|c| blue(c) >= 240), "faster: {quick:?}");
    // Anything else stops it.
    state.settings.lock().unwrap().rgb.as_mut().unwrap().mode = "static".into();
    step(50.0, 50.0, false);
    std::thread::sleep(Duration::from_millis(400));
    assert!(step(50.0, 50.0, false).is_empty(), "breathing must stop");

    // Settings that come from a file (restored backup) reach the lights too, from any mode.
    let rgb = |mode: &str| RgbConfig { mode: mode.into(), r: 0, g: 200, b: 255, brightness: 3, temp_stops: Some(vec![stop(40.0, 0, 255, 0), stop(80.0, 255, 0, 0)]), speed: 3 };
    for (from, to) in [("rainbow", "temperature"), ("rainbow", "breathing"), ("temperature", "rainbow"), ("breathing", "temperature"), ("rainbow", "static"), ("off", "temperature")] {
        state.settings.lock().unwrap().rgb = Some(rgb(from));
        step(50.0, 50.0, false);
        step(50.0, 50.0, false);
        state.settings.lock().unwrap().rgb = Some(rgb(to));
        let mut sent = step(50.0, 50.0, false);
        std::thread::sleep(Duration::from_millis(300));
        sent.extend(step(50.0, 50.0, false));
        assert!(!sent.is_empty(), "{from} -> {to} sent nothing");
    }
    // The controller runs the colour cycle itself: a new speed is sent to it, once.
    state.settings.lock().unwrap().rgb = Some(rgb("rainbow"));
    step(50.0, 50.0, false);
    state.settings.lock().unwrap().rgb.as_mut().unwrap().speed = 5;
    assert_eq!(step(50.0, 50.0, false), ["rgb 0 200 255 3 1 5"]);
    assert!(step(50.0, 50.0, false).is_empty());
    state.settings.lock().unwrap().rgb = Some(rgb("static"));
    step(50.0, 50.0, false);

    // Alert: five consecutive hot ticks, then quiet during the cooldown.
    for _ in 0..8 {
        step(97.0, 50.0, false);
    }
    drop(step);
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert!(toasts[0].contains("97"));

    // A controller other programs can take over is claimed again every few seconds, without
    // re-sending the colour; when such a program closes, the lighting is sent from scratch.
    let mut poll = state.bridge.poll().expect("poll");
    poll.rgb.as_mut().unwrap().kind = "rgb-fusion2".into();
    let ticks = |auto: &mut Automation, n: u64| -> Vec<String> {
        let _ = fs::write(&log, "");
        for _ in 0..n {
            auto.tick(&mut |_: &str, _: String| {}, &state, Some(&poll), Some(50.0), Some(50.0), None);
        }
        std::thread::sleep(Duration::from_millis(80));
        fs::read_to_string(&log).unwrap_or_default().lines().map(|l| l.to_string()).collect()
    };
    assert_eq!(ticks(&mut auto, crate::automation::LIGHT_HOLD_TICKS * 2), ["rgbhold", "rgbhold"]);
    auto.resend_lights(&state);
    assert!(ticks(&mut auto, 1).contains(&"rgb 0 200 255 3 0".to_string()));

    state.bridge.stop();
    let _ = fs::remove_dir_all(&root);
}

/// Ticks the guard and the automation the way the telemetry loop does, with readings made up here.
struct Rig {
    root: PathBuf,
    log: PathBuf,
    state: AppState,
    auto: Automation,
    toasts: Vec<String>,
    /// Fans the guard reported.
    stopped: Vec<String>,
    gpu: Option<f32>,
}

impl Rig {
    fn new(name: &str) -> Self {
        let (root, log, state) = connected(name);
        Self { root, log, state, auto: Automation::default(), toasts: Vec::new(), stopped: Vec::new(), gpu: Some(40.0) }
    }

    fn preset(&self, name: &str) {
        self.state.settings.lock().unwrap().fan_preset = name.into();
    }

    /// `n` seconds with this CPU temperature; returns the commands the helper received.
    fn run(&mut self, poll: &Poll, n: usize, cpu: f32) -> Vec<String> {
        let _ = fs::write(&self.log, "");
        self.seconds(poll, n, cpu);
        std::thread::sleep(Duration::from_millis(80));
        fs::read_to_string(&self.log).unwrap_or_default().lines().map(|l| l.to_string()).collect()
    }

    fn seconds(&mut self, poll: &Poll, n: usize, cpu: f32) {
        for _ in 0..n {
            for e in crate::guard::watch(&self.state, Some(poll), Some(cpu), self.gpu) {
                if let crate::guard::Event::Stopped(f) = e {
                    self.stopped.push(f.name);
                }
            }
            crate::fantest::act(&self.state, Some(poll), Some(cpu), self.gpu);
            let toasts = &mut self.toasts;
            self.auto.tick(&mut |_: &str, b: String| toasts.push(b), &self.state, Some(poll), Some(cpu), self.gpu, None);
        }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.state.bridge.stop();
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Three headers at `percent`, all set by hand or all automatic.
fn board(percent: f32, mode: &str) -> Poll {
    let c = |id: &str, name: &str| FanControl { id: id.into(), name: name.into(), percent: Some(percent), rpm: Some(900.0), mode: mode.into(), ..Default::default() };
    Poll { controls: vec![c("cpu", "CPU Fan"), c("pump", "System Fan #5 / Pump"), c("case", "System Fan #1")], ..Default::default() }
}

#[test]
fn ready_made_presets_leave_pump_headers_to_the_board() {
    let mut rig = Rig::new("pump");
    let poll = board(40.0, "auto");
    rig.preset("silent");
    let sent = rig.run(&poll, 3, 50.0);
    assert!(sent.contains(&"auto pump".to_string()) && !sent.iter().any(|c| c.starts_with("set pump")), "{sent:?}");
    assert!(sent.iter().any(|c| c.starts_with("set case")), "{sent:?}");
    // Full speed is safe for a pump; after that it goes back to the board.
    rig.preset("max");
    assert!(rig.run(&poll, 1, 50.0).contains(&"set pump 100".to_string()));
    rig.preset("balanced");
    let sent = rig.run(&poll, 3, 50.0);
    assert!(sent.contains(&"auto pump".to_string()) && !sent.iter().any(|c| c.starts_with("set pump")), "{sent:?}");
}

#[test]
fn critical_heat_puts_every_fan_at_full_speed_and_then_gives_the_preset_back() {
    let mut rig = Rig::new("critical");
    rig.preset("silent");
    let slow = board(40.0, "manual");
    rig.run(&slow, 3, 50.0);
    let sent = rig.run(&slow, 5, 97.0);
    for id in ["cpu", "pump", "case"] {
        assert!(sent.contains(&format!("set {id} 100")), "{id}: {sent:?}");
    }
    // They are at full speed: nothing more to send, until something slows one down.
    let full = board(100.0, "manual");
    assert!(rig.run(&full, 5, 97.0).is_empty());
    let mut one_slow = full.clone();
    one_slow.controls[2].percent = Some(35.0);
    assert_eq!(rig.run(&one_slow, 1, 97.0), ["set case 100"]);
    // Another preset does not get through while it is hot.
    rig.preset("balanced");
    assert!(rig.run(&full, 5, 97.0).is_empty());
    // Cooled down: the preset chosen in the meantime takes over.
    let sent = rig.run(&full, 20, 50.0);
    assert!(sent.contains(&"auto pump".to_string()) && !sent.iter().any(|c| c.starts_with("set pump")), "{sent:?}");
    assert!(sent.iter().any(|c| c.starts_with("set case") && !c.ends_with(" 100")), "{sent:?}");
}

#[test]
fn a_speed_set_by_hand_comes_back_after_the_heat() {
    let mut rig = Rig::new("by-hand");
    let mut poll = board(40.0, "auto");
    poll.controls[2].mode = "manual".into();
    poll.controls[2].percent = Some(55.0);
    rig.run(&poll, 3, 50.0);
    assert_eq!(rig.run(&poll, 5, 97.0), ["set cpu 100", "set pump 100", "set case 100"]);
    let sent = rig.run(&board(100.0, "manual"), 20, 50.0);
    assert_eq!(sent, ["auto cpu", "auto pump", "auto case", "set case 55"]);
}

#[test]
fn a_custom_curve_comes_back_after_the_heat() {
    let mut rig = Rig::new("curve");
    rig.preset("custom");
    let curve = FanCurve { control_id: "case".into(), enabled: true, source_sensor_id: "t".into(), points: vec![(30.0, 45.0), (90.0, 45.0)], hysteresis_c: 2.0, last_temp: None, last_percent: None, smoother: Default::default() };
    rig.state.fan_curves.lock().unwrap().push(curve);
    let with_source = |mut p: Poll| {
        p.sensors = vec![Sensor { id: "t".into(), value: Some(50.0), ..Default::default() }];
        p
    };
    let sent = rig.run(&with_source(board(45.0, "auto")), 3, 50.0);
    assert!(sent.contains(&"set case 45".to_string()), "{sent:?}");
    // The curve's own setting reads as set by hand too; the curve is what comes back.
    assert_eq!(rig.run(&with_source(board(45.0, "manual")), 5, 97.0).len(), 3);
    let sent = rig.run(&with_source(board(100.0, "manual")), 20, 50.0);
    assert_eq!(sent, ["auto cpu", "auto pump", "auto case", "set case 45", "set cpu 45", "set pump 45"]);
}

#[test]
fn one_heat_event_does_not_notify_twice() {
    let mut rig = Rig::new("one-toast");
    // Both limits are 95 °C out of the box; the guard says it, so the plain alert stays quiet.
    rig.run(&board(100.0, "auto"), 20, 97.0);
    assert!(rig.toasts.is_empty(), "{:?}", rig.toasts);
    rig.state.settings.lock().unwrap().guard.boost = false;
    rig.run(&board(100.0, "auto"), 20, 97.0);
    assert_eq!(rig.toasts.len(), 1);
}

#[test]
fn a_fan_shown_as_driven_by_the_preset_stays_so_between_two_readings() {
    let mut rig = Rig::new("shown-mode");
    let bridge = rig.state.bridge.clone();
    // What the window would show right after a reading, before the automation has had its turn.
    let shown = || {
        let poll = bridge.poll().expect("poll");
        (poll, bridge.state().controls.into_iter().map(|c| c.mode).collect::<Vec<_>>())
    };
    rig.preset("balanced");
    rig.run(&shown().0, 1, 50.0);
    for _ in 0..3 {
        let (poll, modes) = shown();
        assert_eq!(modes, ["curve", "curve"]);
        rig.run(&poll, 1, 50.0);
    }
    // Handed back to the board: the helper's own word counts again.
    rig.preset("auto");
    rig.run(&shown().0, 1, 50.0);
    assert_eq!(shown().1, ["auto", "auto"]);
}

fn curve(id: &str, source: &str, points: &[(f32, f32)]) -> FanCurve {
    FanCurve { control_id: id.into(), enabled: true, source_sensor_id: source.into(), points: points.to_vec(), hysteresis_c: 2.0, last_temp: None, last_percent: None, smoother: Default::default() }
}

/// The speeds sent to one fan, in order.
fn speeds(sent: &[String], id: &str) -> Vec<f32> {
    sent.iter().filter_map(|c| c.strip_prefix(&format!("set {id} "))?.parse().ok()).collect()
}

#[test]
fn a_curve_can_follow_the_hotter_of_cpu_and_gpu() {
    let mut rig = Rig::new("hottest");
    rig.preset("custom");
    // As many percent as degrees.
    rig.state.fan_curves.lock().unwrap().push(curve("case", crate::telemetry::HOTTEST, &[(30.0, 30.0), (90.0, 90.0)]));
    let poll = board(40.0, "manual");
    assert_eq!(speeds(&rig.run(&poll, 3, 50.0), "case"), [50.0]);
    rig.gpu = Some(70.0);
    assert_eq!(speeds(&rig.run(&poll, 20, 50.0), "case").last(), Some(&70.0), "the GPU is hotter now");
    // The GPU cannot be read (asleep): the CPU alone decides.
    rig.gpu = None;
    assert_eq!(speeds(&rig.run(&poll, 20, 50.0), "case").last(), Some(&50.0));
}

/// Quiet hours that are on right now, whatever the time.
fn night(max_percent: u32) -> crate::nightfan::NightLimit {
    let now = crate::lightsched::minute_of_day();
    let hhmm = |m: u32| format!("{:02}:{:02}", m % 1440 / 60, m % 60);
    crate::nightfan::NightLimit { enabled: true, from: hhmm(now + 1320), to: hhmm(now + 120), max_percent }
}

impl Rig {
    fn night(&self, limit: crate::nightfan::NightLimit) {
        self.state.settings.lock().unwrap().fan_night = limit;
    }
}

#[test]
fn presets_stay_under_the_night_limit_and_pumps_do_not_have_one() {
    let mut rig = Rig::new("night-preset");
    let poll = board(40.0, "manual");
    rig.preset("max");
    rig.night(night(40));
    let sent = rig.run(&poll, 5, 60.0);
    assert_eq!((speeds(&sent, "case"), speeds(&sent, "cpu"), speeds(&sent, "pump")), (vec![40.0], vec![40.0], vec![100.0]));
    // Morning: back up to what the preset wants.
    rig.night(Default::default());
    assert_eq!(speeds(&rig.run(&poll, 30, 60.0), "case").last(), Some(&100.0));
}

#[test]
fn the_night_limit_starts_and_ends_even_while_the_temperature_stands_still() {
    let mut rig = Rig::new("night-steady");
    let poll = board(40.0, "manual");
    rig.preset("performance");
    let day = *speeds(&rig.run(&poll, 20, 70.0), "case").last().unwrap();
    assert!(day > 50.0, "{day}");
    // A little cooler than the last time the fans were set: too little to change them by itself.
    rig.run(&poll, 20, 69.5);
    rig.night(night(40));
    assert_eq!(speeds(&rig.run(&poll, 30, 69.5), "case").last(), Some(&40.0));
    rig.night(Default::default());
    assert_eq!(speeds(&rig.run(&poll, 30, 69.5), "case").last(), Some(&day));
}

#[test]
fn curves_have_the_night_limit_but_not_pumps_or_speeds_set_by_hand() {
    let mut rig = Rig::new("night-curve");
    rig.preset("custom");
    rig.night(night(40));
    for id in ["case", "pump"] {
        rig.state.fan_curves.lock().unwrap().push(curve(id, crate::telemetry::HOTTEST, &[(30.0, 80.0), (90.0, 80.0)]));
    }
    let mut poll = board(80.0, "manual");
    rig.run(&poll, 1, 50.0);
    let sent = rig.run(&poll, 20, 50.0);
    assert!(speeds(&sent, "cpu").is_empty(), "set by hand: {sent:?}");
    rig.night(Default::default());
    rig.run(&poll, 30, 50.0);
    rig.night(night(40));
    poll.controls[0].percent = Some(90.0);
    let sent = rig.run(&poll, 30, 50.0);
    assert_eq!((speeds(&sent, "case").last(), speeds(&sent, "pump"), speeds(&sent, "cpu")), (Some(&40.0), vec![], vec![]));
}

#[test]
fn critical_heat_goes_over_the_night_limit_which_then_rests_for_half_an_hour() {
    let mut rig = Rig::new("night-heat");
    let poll = board(40.0, "manual");
    let limit = |r: &Rig| r.state.bridge.state().fan_limit;
    rig.preset("performance");
    rig.night(night(40));
    assert!(speeds(&rig.run(&poll, 5, 80.0), "case").iter().all(|p| *p <= 40.0));
    assert_eq!(limit(&rig), Some(40.0));
    let sent = rig.run(&poll, 5, 97.0);
    for id in ["cpu", "pump", "case"] {
        assert_eq!(speeds(&sent, id).last(), Some(&100.0), "{id}: {sent:?}");
    }
    assert_eq!(limit(&rig), None);
    // Cooled down: with the limit back at once it would only get hot again.
    let sent = rig.run(&board(100.0, "manual"), 60, 80.0);
    assert!(speeds(&sent, "case").last().is_some_and(|p| *p > 60.0), "{sent:?}");
    assert_eq!(limit(&rig), None);
    let sent = rig.run(&poll, 1800, 80.0);
    assert_eq!(speeds(&sent, "case").last(), Some(&40.0));
    assert_eq!(limit(&rig), Some(40.0));
}

#[test]
fn the_night_limit_is_shown_only_where_it_applies_and_counts_as_another_fan_setup() {
    let mut rig = Rig::new("night-shown");
    let poll = board(40.0, "auto");
    rig.preset("balanced");
    rig.run(&poll, 1, 50.0);
    let day = crate::telemetry::fan_setup(&rig.state, None);
    rig.night(night(40));
    rig.run(&poll, 1, 50.0);
    assert_eq!(rig.state.bridge.state().fan_limit, Some(40.0));
    assert_ne!(crate::telemetry::fan_setup(&rig.state, None), day, "cooling is compared only under the same limit");
    // The board runs the fans by itself: we have nothing to limit.
    rig.preset("auto");
    rig.run(&poll, 1, 50.0);
    assert_eq!(rig.state.bridge.state().fan_limit, None);
}

impl Rig {
    /// As if the user had pressed the button, with a cool computer.
    fn try_out(&self, id: &str, kind: Kind, poll: &Poll) {
        let c = poll.controls.iter().find(|c| c.id == id).unwrap();
        self.state.fan_test.lock().unwrap().begin(c, kind);
    }

    fn outcome(&self) -> Option<Outcome> {
        self.state.fan_test.lock().unwrap().view().ended.map(|e| e.outcome)
    }
}

#[test]
fn a_fan_being_found_is_left_alone_by_the_preset_and_returned_to_it() {
    let mut rig = Rig::new("find-preset");
    let poll = board(40.0, "manual");
    rig.preset("balanced");
    rig.run(&poll, 3, 50.0);
    rig.try_out("case", Kind::Find, &poll);
    // It would get warmer and faster meanwhile, like the CPU fan does.
    let sent = rig.run(&poll, 8, 70.0);
    assert_eq!(speeds(&sent, "case"), [100.0], "{sent:?}");
    assert!(!speeds(&sent, "cpu").is_empty() && !sent.contains(&"auto case".to_string()), "{sent:?}");
    let sent = rig.run(&poll, 1, 70.0);
    assert_eq!(rig.outcome(), Some(Outcome::Found));
    assert_eq!(sent.iter().filter(|c| c.contains("case")).count(), 2, "{sent:?}");
    assert!(sent.contains(&"auto case".to_string()) && speeds(&sent, "case")[0] < 100.0, "{sent:?}");
    // Pumps go back to the board.
    rig.try_out("pump", Kind::Find, &poll);
    let sent = rig.run(&poll, 12, 70.0);
    assert_eq!(sent.iter().filter(|c| c.contains("pump")).collect::<Vec<_>>(), ["set pump 100", "auto pump"]);
}

#[test]
fn a_fan_set_by_hand_gets_its_speed_back() {
    let mut rig = Rig::new("find-hand");
    rig.preset("custom");
    let poll = board(55.0, "manual");
    rig.run(&poll, 2, 50.0);
    rig.try_out("case", Kind::Find, &poll);
    let sent = rig.run(&poll, 12, 50.0);
    assert_eq!(sent, ["set case 100", "auto case", "set case 55"]);
    // Another preset was chosen meanwhile: that one counts, once the fan is back.
    rig.try_out("case", Kind::Find, &poll);
    rig.run(&poll, 3, 50.0);
    rig.preset("silent");
    let sent = rig.run(&poll, 3, 50.0);
    assert!(sent.contains(&"auto cpu".to_string()) && !sent.iter().any(|c| c.contains("case")), "{sent:?}");
    let sent = rig.run(&poll, 5, 50.0);
    assert!(sent.contains(&"auto case".to_string()) && !sent.contains(&"set case 55".to_string()), "{sent:?}");
    assert_eq!(speeds(&sent, "case").len(), 1, "driven by the preset: {sent:?}");
}

#[test]
fn a_fan_on_a_curve_goes_back_to_its_curve() {
    let mut rig = Rig::new("find-curve");
    rig.preset("custom");
    rig.state.fan_curves.lock().unwrap().push(curve("case", crate::telemetry::HOTTEST, &[(30.0, 45.0), (90.0, 45.0)]));
    let poll = board(45.0, "manual");
    rig.run(&poll, 3, 50.0);
    rig.try_out("case", Kind::Find, &poll);
    let sent = rig.run(&poll, 12, 50.0);
    assert_eq!(sent, ["set case 100", "auto case", "set case 45"]);
}

#[test]
fn critical_heat_ends_a_test_and_the_speed_from_before_it_comes_back_later() {
    let mut rig = Rig::new("test-heat");
    rig.preset("custom");
    rig.run(&board(55.0, "manual"), 2, 50.0);
    rig.try_out("case", Kind::Find, &board(55.0, "manual"));
    // The reading of the first second is from before the test changed anything.
    rig.run(&board(55.0, "manual"), 1, 50.0);
    let mut during = board(55.0, "manual");
    during.controls[2].percent = Some(100.0);
    let sent = rig.run(&during, 5, 97.0);
    assert_eq!(rig.outcome(), Some(Outcome::Hot));
    for id in ["cpu", "pump", "case"] {
        assert_eq!(speeds(&sent, id).last(), Some(&100.0), "{id}: {sent:?}");
    }
    let sent = rig.run(&board(100.0, "manual"), 20, 50.0);
    assert_eq!(speeds(&sent, "case"), [55.0], "not the speed of the test: {sent:?}");
}

#[test]
fn a_measurement_is_saved_and_the_guard_uses_it_but_does_not_warn_during_it() {
    let mut rig = Rig::new("measure");
    rig.preset("silent");
    let mut poll = board(40.0, "manual");
    rig.run(&poll, 40, 50.0);
    rig.try_out("case", Kind::Measure, &poll);
    for _ in 0..100 {
        // The fan does what it is told: it needs 27 % to start and 15 % to keep turning.
        if let Some(r) = rig.state.fan_test.lock().unwrap().view().running {
            let turning = poll.controls[2].rpm.unwrap() > 0.0;
            let duty = r.percent;
            poll.controls[2].percent = Some(duty);
            poll.controls[2].rpm = Some(if duty >= if turning { 15.0 } else { 27.0 } { duty * 18.0 } else { 0.0 });
        }
        rig.seconds(&poll, 1, 50.0);
        if rig.outcome().is_some() {
            break;
        }
    }
    assert_eq!(rig.outcome(), Some(Outcome::Measured));
    assert!(rig.stopped.is_empty(), "{:?}", rig.stopped);
    let info = rig.state.settings.lock().unwrap().fan_info["case"].clone();
    assert_eq!((info.start_percent, info.max_rpm), (Some(28.0), Some(1800.0)));
    let on_disk: Settings = crate::util::load_json(&rig.state.settings_path()).expect("saved");
    assert_eq!(on_disk.fan_info["case"], info);

    // From now on it is known to be a fan: standing still from the first second on is a fault.
    *rig.state.guard.lock().unwrap() = Default::default();
    poll.controls[2].rpm = Some(0.0);
    poll.controls[2].percent = Some(24.0);
    rig.run(&poll, 30, 50.0);
    assert!(rig.stopped.is_empty(), "too slow to start");
    poll.controls[2].percent = Some(30.0);
    rig.run(&poll, 30, 50.0);
    assert_eq!(rig.stopped, ["System Fan #1"]);
}

#[test]
fn a_test_ends_with_the_helper_or_when_the_user_stops_it() {
    let mut rig = Rig::new("test-ends");
    let poll = board(40.0, "manual");
    rig.preset("balanced");
    rig.run(&poll, 2, 50.0);
    rig.try_out("case", Kind::Measure, &poll);
    rig.run(&poll, 2, 50.0);
    rig.state.fan_test.lock().unwrap().stop();
    let sent = rig.run(&poll, 1, 50.0);
    assert!(sent.contains(&"auto case".to_string()), "{sent:?}");
    assert_eq!(rig.outcome(), Some(Outcome::Cancelled));
    rig.state.fan_test.lock().unwrap().stop();
    assert_eq!(rig.outcome(), None, "read and closed");
    rig.try_out("case", Kind::Find, &poll);
    crate::fantest::act(&rig.state, None, Some(50.0), None);
    assert_eq!((rig.outcome(), rig.state.fan_test.lock().unwrap().busy()), (Some(Outcome::Lost), None));
}

#[test]
fn the_users_name_for_a_fan_is_shown_and_can_mark_it_as_a_pump() {
    let rig = Rig::new("names");
    let first = rig.state.bridge.poll().unwrap().controls[0].clone();
    assert_eq!((first.shown_name(), first.is_pump()), (first.name.as_str(), false));
    rig.state.bridge.set_fan_names([(first.id.clone(), "Pompa".to_string())].into());
    let named = rig.state.bridge.poll().unwrap().controls[0].clone();
    assert_eq!((named.shown_name(), named.is_pump(), named.name.as_str()), ("Pompa", true, first.name.as_str()));
    assert_eq!(rig.state.bridge.state().controls[0].label.as_deref(), Some("Pompa"));
    // A pump header stays one, whatever it is called.
    let header = FanControl { name: "System Fan #5 / Pump".into(), label: Some("Ön fan".into()), ..Default::default() };
    assert!(header.is_pump());
}

/// A helper with a lighting connection whose sensor reads take 600 ms.
const SLOW_BRIDGE: &str = r#"
import net from 'node:net';
import fs from 'node:fs';
const a = process.argv;
const log = a[2];
const port = +a[a.indexOf('--connect') + 1];
const token = a[a.indexOf('--token') + 1];
const ok = JSON.stringify({ ok: true }) + '\n';
const serve = (s, handle) => {
  let buf = '';
  s.on('error', () => {});
  s.on('data', (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf('\n')) >= 0) { handle(buf.slice(0, i).trim()); buf = buf.slice(i + 1); }
  });
};
const main = net.connect(port, '127.0.0.1', () => {
  const light = net.connect(port, '127.0.0.1', () => { light.write('light ' + token + '\n'); main.write('hello ' + token + ' 1 light\n'); });
  serve(light, (l) => { if (l === 'rgb drop') light.destroy(); else { fs.appendFileSync(log, 'light ' + l + '\n'); light.write(ok); } });
});
serve(main, (l) => {
  if (l === 'poll') setTimeout(() => main.write(JSON.stringify({ sensors: [], controls: [], fps: [], fpsAvailable: false }) + '\n'), 600);
  else if (l === 'quit') process.exit(0);
  else { fs.appendFileSync(log, 'main ' + l + '\n'); main.write(ok); }
});
main.on('close', () => process.exit(0));
"#;

#[test]
fn a_colour_fade_does_not_wait_for_sensor_reads() {
    let root = std::env::temp_dir().join(format!("pcm-test-light-line-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let log = root.join("commands.log");
    let script = root.join("slow.mjs");
    fs::write(&script, SLOW_BRIDGE).unwrap();
    let cmd = root.join("slow.cmd");
    fs::write(&cmd, format!("@node \"{}\" \"{}\" %*\r\n", script.display(), log.display())).unwrap();
    let bridge = bridge::Bridge::new();
    bridge.start(Some(cmd), false, false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !bridge.is_running() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(bridge.has_light_line(), "no lighting connection: {:?}", bridge.state().message);

    // Breathing while the sensors are being read the whole time.
    let lighting = crate::fade::Lighting::new(bridge.clone());
    let reader = {
        let bridge = bridge.clone();
        std::thread::spawn(move || (0..3).all(|_| bridge.poll().is_some()))
    };
    lighting.breathe([255, 0, 0], 10, 3);
    std::thread::sleep(Duration::from_millis(1500));
    lighting.send_now("rgb 1 2 3 4 0", Some([1, 2, 3])).unwrap();
    assert!(reader.join().unwrap(), "sensor reads still answered");
    let sent = fs::read_to_string(&log).unwrap();
    let reds: Vec<i32> = sent.lines().filter_map(|l| l.strip_prefix("light rgb ")?.strip_suffix(" 0 0 10 0")?.parse().ok()).collect();
    let jump = reds.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap_or(255);
    assert!(reds.len() >= 25 && jump <= 20, "{} colours in 1.5 s, largest jump {jump}", reds.len());
    assert_eq!(sent.lines().last(), Some("light rgb 1 2 3 4 0"));

    // Without that connection lighting goes on over the main one.
    bridge.light("rgb drop").unwrap();
    bridge.light("rgb 5 6 7 8 0").unwrap();
    assert!(!bridge.has_light_line());
    assert_eq!(fs::read_to_string(&log).unwrap().lines().last(), Some("main rgb 5 6 7 8 0"));

    bridge.stop();
    let _ = fs::remove_dir_all(&root);
}

impl Rig {
    /// The helper has to have reported its fans once, as it does in the app.
    fn turbo(&self) -> Result<bool, String> {
        self.state.bridge.poll();
        crate::turbo::toggle(&self.state)
    }
}

#[test]
fn turbo_runs_every_fan_at_full_speed_for_two_minutes_and_gives_the_preset_back() {
    let mut rig = Rig::new("turbo");
    rig.preset("silent");
    let slow = board(40.0, "manual");
    rig.run(&slow, 3, 50.0);
    assert_eq!(rig.turbo(), Ok(true));
    assert_eq!(rig.run(&slow, 1, 50.0), ["set cpu 100", "set pump 100", "set case 100"]);
    let full = board(100.0, "manual");
    assert!(rig.run(&full, 118, 50.0).is_empty());
    assert_eq!(rig.state.turbo.lock().unwrap().left(), Some(1));
    assert!(rig.run(&full, 1, 50.0).is_empty(), "the last of 120 seconds");
    assert_eq!(rig.state.turbo.lock().unwrap().left(), None);
    let sent = rig.run(&full, 3, 50.0);
    assert!(sent.contains(&"auto pump".to_string()) && !sent.iter().any(|c| c.starts_with("set pump")), "{sent:?}");
    assert!(sent.iter().any(|c| c.starts_with("set case") && !c.ends_with(" 100")), "{sent:?}");
}

#[test]
fn turbo_can_be_ended_early_and_a_speed_set_by_hand_comes_back() {
    let mut rig = Rig::new("turbo-early");
    let mut poll = board(40.0, "auto");
    poll.controls[2].mode = "manual".into();
    poll.controls[2].percent = Some(55.0);
    rig.run(&poll, 2, 50.0);
    assert_eq!(crate::turbo::check_off(&rig.state), Ok(()));
    assert_eq!(rig.turbo(), Ok(true));
    assert!(crate::turbo::check_off(&rig.state).is_err());
    rig.run(&poll, 5, 50.0);
    assert_eq!(rig.turbo(), Ok(false));
    assert_eq!(rig.run(&board(100.0, "manual"), 3, 50.0), ["auto cpu", "auto pump", "auto case", "set case 55"]);
}

#[test]
fn turbo_goes_over_the_night_limit_which_is_back_right_after_it() {
    let mut rig = Rig::new("turbo-night");
    rig.preset("max");
    rig.night(night(40));
    let poll = board(40.0, "manual");
    rig.run(&poll, 3, 50.0);
    rig.turbo().unwrap();
    assert!(rig.run(&poll, 1, 50.0).contains(&"set case 100".to_string()));
    rig.turbo().unwrap();
    let sent = rig.run(&board(100.0, "manual"), 30, 50.0);
    assert_eq!(speeds(&sent, "case").last(), Some(&40.0), "{sent:?}");
}

#[test]
fn heat_that_comes_during_turbo_keeps_the_fans_up_after_it() {
    let mut rig = Rig::new("turbo-heat");
    rig.preset("silent");
    rig.run(&board(40.0, "manual"), 3, 50.0);
    rig.turbo().unwrap();
    rig.run(&board(40.0, "manual"), 1, 50.0);
    let full = board(100.0, "manual");
    rig.run(&full, 10, 97.0);
    rig.turbo().unwrap();
    assert!(rig.run(&full, 5, 97.0).is_empty(), "still critical");
    let sent = rig.run(&full, 20, 50.0);
    assert!(sent.iter().any(|c| c.starts_with("set case") && !c.ends_with(" 100")), "{sent:?}");
}

/// The fan stands still when turbo comes, so its test first gets it turning again.
#[test]
fn turbo_ends_a_measurement_and_the_speed_from_before_it_comes_back() {
    let mut rig = Rig::new("turbo-test");
    rig.preset("custom");
    let before = board(55.0, "manual");
    rig.run(&before, 2, 50.0);
    rig.try_out("case", Kind::Measure, &before);
    rig.run(&before, 1, 50.0);
    let during = |percent: f32, rpm: f32| {
        let mut p = board(55.0, "manual");
        p.controls[2].percent = Some(percent);
        p.controls[2].rpm = Some(rpm);
        p
    };
    let phase = |rig: &Rig| rig.state.fan_test.lock().unwrap().view().running.map(|r| r.phase);
    for _ in 0..20 {
        if phase(&rig) == Some(crate::fantest::Phase::Top) {
            rig.run(&during(100.0, 900.0), 1, 50.0);
        }
    }
    rig.run(&during(0.0, 0.0), 2, 50.0);
    assert_eq!(phase(&rig), Some(crate::fantest::Phase::Climb));
    assert_eq!(rig.turbo(), Ok(true));
    let sent = rig.run(&during(0.0, 0.0), 3, 50.0);
    assert_eq!(speeds(&sent, "case").last(), Some(&100.0), "{sent:?}");
    rig.run(&during(100.0, 900.0), 5, 50.0);
    assert_eq!(rig.outcome(), Some(Outcome::Cancelled));
    let full = board(100.0, "manual");
    let sent = rig.run(&full, 2, 50.0);
    assert!(!speeds(&sent, "case").contains(&55.0), "turbo goes on: {sent:?}");
    assert_eq!(rig.turbo(), Ok(false));
    let sent = rig.run(&full, 3, 50.0);
    assert_eq!((speeds(&sent, "case"), speeds(&sent, "cpu")), (vec![55.0], vec![55.0]), "{sent:?}");
}

#[test]
fn turbo_needs_the_helper() {
    let rig = Rig::new("turbo-off");
    rig.state.bridge.stop();
    assert_eq!(crate::turbo::toggle(&rig.state), Err("Sensör köprüsü çalışmıyor".into()));
    assert_eq!(rig.state.turbo.lock().unwrap().left(), None);
}

#[test]
fn lights_switched_off_stay_off_until_they_are_switched_on_again() {
    use crate::shortcuts::toggle_lights;
    let mut rig = Rig::new("lights-off");
    let poll = rig.state.bridge.poll().unwrap();
    let light = |mode: &str, r: u8| RgbConfig { mode: mode.into(), r, g: 200, b: 255, brightness: 3, temp_stops: None, speed: 3 };
    let lights = |rig: &mut Rig, game: Option<&str>| {
        let _ = fs::write(&rig.log, "");
        rig.auto.tick(&mut |_: &str, _: String| {}, &rig.state, Some(&poll), Some(50.0), Some(50.0), game);
        std::thread::sleep(Duration::from_millis(80));
        let sent = fs::read_to_string(&rig.log).unwrap_or_default();
        sent.lines().filter(|l| l.starts_with("rgb ")).map(str::to_string).collect::<Vec<_>>()
    };
    // Nothing to give back later: not switched off.
    assert_eq!(toggle_lights(&rig.state), Err("Önce Aydınlatma sayfasından bir ışık seçin".into()));
    rig.state.settings.lock().unwrap().rgb = Some(light("off", 0));
    assert_eq!(toggle_lights(&rig.state), Err("Işıklar zaten kapalı; açmak için Aydınlatma sayfasından bir ışık seçin".into()));

    rig.state.settings.lock().unwrap().rgb = Some(light("static", 0));
    assert_eq!(lights(&mut rig, None), ["rgb 0 200 255 3 0"]);
    assert_eq!(toggle_lights(&rig.state), Ok(true));
    assert_eq!(lights(&mut rig, None), ["rgb 0 200 255 0 0"]);
    assert!(lights(&mut rig, None).is_empty());
    let on_disk: Settings = serde_json::from_str(&fs::read_to_string(rig.state.settings_path()).unwrap()).unwrap();
    assert!(on_disk.lights_off, "still off after a restart");
    // A game's own lights do not bring them back either.
    let look = crate::state::GameLook { fan_preset: "none".into(), rgb: Some(light("static", 9)) };
    rig.state.settings.lock().unwrap().game_looks.insert("g".into(), look);
    let sent = lights(&mut rig, Some("g"));
    assert!(sent.iter().all(|c| c.ends_with(" 0 0")), "{sent:?}");
    assert_eq!(toggle_lights(&rig.state), Ok(false));
    assert_eq!(lights(&mut rig, None), ["rgb 0 200 255 3 0"]);

    rig.state.bridge.stop();
    assert_eq!(toggle_lights(&rig.state), Err("Sensör köprüsü çalışmıyor".into()));
}
