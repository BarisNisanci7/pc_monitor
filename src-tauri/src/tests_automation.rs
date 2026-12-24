//! Drives the fan-preset / lighting / alert automation against a scripted helper that
//! reports two fans and an RGB keyboard and records every command it receives.

use crate::automation::Automation;
use crate::state::{AppState, RgbConfig, Settings};
use crate::{bridge, hardware};
use std::collections::VecDeque;
use std::fs;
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
    else { fs.appendFileSync(log, line + '\n'); s.write(JSON.stringify({ ok: true }) + '\n'); }
  }
});
s.on('close', () => process.exit(0));
"#;

#[test]
fn automation_drives_fans_and_lighting_through_the_bridge() {
    let root = std::env::temp_dir().join(format!("pcm-test-automation-{}", std::process::id()));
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
        new_apps: Default::default(),
    };
    state.bridge.start(Some(cmd), false, false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !state.bridge.is_running() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(state.bridge.is_running(), "fake bridge did not connect: {:?}", state.bridge.state().message);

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
    state.settings.lock().unwrap().rgb = Some(RgbConfig { mode: "static".into(), r: 0, g: 200, b: 255, brightness: 3, temp_stops: None });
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
            rgb: Some(RgbConfig { mode: "static".into(), r: 255, g: 0, b: 0, brightness: 2, temp_stops: None }),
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
    // Anything else stops it.
    state.settings.lock().unwrap().rgb.as_mut().unwrap().mode = "static".into();
    step(50.0, 50.0, false);
    std::thread::sleep(Duration::from_millis(400));
    assert!(step(50.0, 50.0, false).is_empty(), "breathing must stop");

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
