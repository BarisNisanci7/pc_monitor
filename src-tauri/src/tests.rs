//! Integration-style tests that run against the real machine and a temp directory.

use crate::games::Game;
use crate::{automation, battery, benchmark, bridge, games, gpu, hardware, lightsched, logs, optimizer, powersource, profiles, state, winproc};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pcm-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// False on GitHub's test machines: virtual, without a real screen or graphics card.
fn real_pc() -> bool {
    std::env::var_os("CI").is_none()
}

fn fake_game(root: &PathBuf) -> Game {
    let dir = root.join("game");
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::write(dir.join("bin").join("game.exe"), b"exe").unwrap();
    fs::write(dir.join("settings.ini"), b"vanilla=1").unwrap();
    Game {
        id: "test-game".into(),
        name: "Test Game".into(),
        source: "manual".into(),
        install_dir: dir.to_string_lossy().to_string(),
        exe: None,
        running: false,
    }
}

#[test]
fn hardware_detects_this_machine() {
    let hw = hardware::detect();
    println!("{}", serde_json::to_string_pretty(&hw).unwrap());
    assert!(hw.cpu.logical_cores > 0 && hw.cpu.physical_cores > 0);
    assert!(hw.memory_total_mb > 1024);
    assert!(!hw.monitors.is_empty() || !real_pc());
    let covered: u64 = hw.cpu.groups.iter().map(|g| g.logical_cpus.len() as u64).sum();
    assert_eq!(covered, hw.cpu.logical_cores as u64, "core groups must cover every logical CPU");
    if hw.cpu.topology == "hybrid" {
        assert!(hw.cpu.game_mask.is_some() && hw.cpu.background_mask.is_some());
    }
}

#[test]
fn gpu_sampling_nvml_and_pdh() {
    let gpus = hardware::detect_gpus();
    println!("gpus: {gpus:?}  nvml: {}", gpu::nvml_available());
    let mut reader = gpu::GpuReader::new(&gpus);
    std::thread::sleep(Duration::from_millis(1100));
    println!("default path: {:?}", reader.sample());
    // Force the vendor-neutral path that AMD / Intel systems use.
    std::env::set_var("PCM_FORCE_PDH", "1");
    let mut pdh = gpu::GpuReader::new(&gpus);
    std::thread::sleep(Duration::from_millis(1100));
    let s = pdh.sample();
    println!("pdh path: {s:?}");
    std::env::remove_var("PCM_FORCE_PDH");
    if !gpus.is_empty() && real_pc() {
        assert!(s.is_some(), "PDH fallback should produce a sample");
    }
}

#[test]
fn thermal_zone_cpu_temperature() {
    // Not every machine has an ACPI thermal zone; where one exists the reading must be sane.
    let Some(mut zones) = gpu::ThermalZones::new() else {
        println!("no thermal zone counters");
        return;
    };
    std::thread::sleep(Duration::from_millis(1100));
    let t = zones.sample();
    println!("thermal zone: {t:?}");
    if let Some(t) = t {
        assert!((1.0..125.0).contains(&t), "implausible temperature {t}");
    }
}

#[test]
fn power_plans_and_process_control() {
    let plans = winproc::list_power_plans();
    println!("{plans:?}");
    assert!(plans.iter().filter(|p| p.active).count() == 1);
    // Re-applying the active plan must succeed and change nothing.
    let active = winproc::active_power_plan().unwrap();
    winproc::set_power_plan(&active).unwrap();
    assert_eq!(winproc::active_power_plan().unwrap(), active);

    // Priority + affinity round-trip on a child process we own.
    let mut child = std::process::Command::new("cmd").args(["/c", "ping -n 6 127.0.0.1 >nul"]).spawn().unwrap();
    let pid = child.id();
    let (orig_mask, system) = winproc::get_affinity(pid).unwrap();
    winproc::set_priority(pid, winproc::priority_from_name("belowNormal").unwrap()).unwrap();
    assert_eq!(winproc::priority_name(winproc::get_priority(pid).unwrap()), Some("belowNormal"));
    winproc::set_affinity(pid, 0b11).unwrap();
    assert_eq!(winproc::get_affinity(pid).unwrap().0, 0b11 & system);
    winproc::set_affinity(pid, orig_mask).unwrap();
    assert_eq!(winproc::get_affinity(pid).unwrap().0, orig_mask);
    let _ = child.kill();
}

#[test]
fn game_scan_runs() {
    let dir = temp("scan");
    let found = games::scan_all(&dir);
    for g in &found {
        println!("{:6} {} -> {}", g.source, g.name, g.install_dir);
    }
    let manual = games::make_manual(r"C:\Windows\System32\notepad.exe", None).unwrap();
    assert_eq!(manual.name, "notepad");
    games::save_manual(&dir, &[manual]).unwrap();
    assert_eq!(games::load_manual(&dir).len(), 1);
}

#[test]
fn profile_link_and_restore_roundtrip() {
    let root = temp("profiles");
    let data = root.join("data");
    let game = fake_game(&root);
    let gdir = PathBuf::from(&game.install_dir);

    let p = profiles::create(&data, &game.id, "Modlu", "test").unwrap();
    let store = data.join("profiles").join("test-game").join(&p.id).join("files");
    fs::create_dir_all(store.join("mods").join("sub")).unwrap();
    fs::write(store.join("mods").join("sub").join("a.archive"), b"mod-a").unwrap(); // new directory
    fs::write(store.join("settings.ini"), b"modded=1").unwrap(); // shadows a vanilla file
    fs::write(store.join("bin").join("x"), b"").unwrap_err(); // bin does not exist in store yet
    fs::create_dir_all(store.join("bin")).unwrap();
    fs::write(store.join("bin").join("hook.dll"), b"dll").unwrap(); // new file in existing dir

    let r = profiles::activate(&data, &game, Some(&p.id)).unwrap();
    println!("activate: {r:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!((r.linked_dirs, r.linked_files + r.copied_files, r.backed_up), (1, 2, 1));
    assert_eq!(fs::read(gdir.join("settings.ini")).unwrap(), b"modded=1");
    assert_eq!(fs::read(gdir.join("settings.ini.pcm-vanilla")).unwrap(), b"vanilla=1");
    assert_eq!(fs::read(gdir.join("mods").join("sub").join("a.archive")).unwrap(), b"mod-a");
    assert!(junction::exists(gdir.join("mods")).unwrap());
    assert!(gdir.join("bin").join("hook.dll").is_file());
    assert_eq!(profiles::list(&data, &game.id).active_id.as_deref(), Some(p.id.as_str()));
    // A file the game writes inside a linked folder lands in the profile, not the game.
    fs::write(gdir.join("mods").join("runtime.cfg"), b"x").unwrap();
    assert!(profiles::delete(&data, &game.id, &p.id).is_err(), "active profile must not be deletable");

    let r = profiles::activate(&data, &game, None).unwrap();
    println!("vanilla: {r:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(r.restored, 1);
    assert_eq!(fs::read(gdir.join("settings.ini")).unwrap(), b"vanilla=1");
    assert!(!gdir.join("settings.ini.pcm-vanilla").exists());
    assert!(!gdir.join("mods").exists());
    assert!(!gdir.join("bin").join("hook.dll").exists());
    assert!(gdir.join("bin").join("game.exe").is_file());
    // The profile's own files survive deactivation.
    assert_eq!(fs::read(store.join("mods").join("sub").join("a.archive")).unwrap(), b"mod-a");
    assert!(store.join("mods").join("runtime.cfg").is_file());

    // Snapshot → manual mod install → capture into a second profile.
    assert_eq!(profiles::take_snapshot(&data, &game).unwrap(), 2);
    fs::create_dir_all(gdir.join("plugins")).unwrap();
    fs::write(gdir.join("plugins").join("new.dll"), b"new").unwrap();
    let p2 = profiles::create(&data, &game.id, "Yakalanan", "").unwrap();
    let c = profiles::capture(&data, &game, &p2.id).unwrap();
    assert_eq!(c.moved, 1);
    assert!(!gdir.join("plugins").exists(), "emptied folder is removed");
    profiles::activate(&data, &game, Some(&p2.id)).unwrap();
    assert_eq!(fs::read(gdir.join("plugins").join("new.dll")).unwrap(), b"new");
    profiles::activate(&data, &game, None).unwrap();

    // Running games are refused.
    let mut running = game.clone();
    running.running = true;
    assert!(profiles::activate(&data, &running, Some(&p.id)).is_err());

    // Config backup / restore.
    let ini = gdir.join("settings.ini").to_string_lossy().to_string();
    profiles::set_config_paths(&data, &game.id, vec![ini.clone()]).unwrap();
    let b = profiles::backup_configs(&data, &game.id, "ilk").unwrap();
    fs::write(&ini, b"broken").unwrap();
    assert_eq!(profiles::restore_config_backup(&data, &game.id, &b.id).unwrap(), 1);
    assert_eq!(fs::read(&ini).unwrap(), b"vanilla=1");
    assert_eq!(profiles::list_config_backups(&data, &game.id).len(), 2, "restore keeps a safety backup");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn log_analysis_finds_readable_problems() {
    let root = temp("logs");
    let game = fake_game(&root);
    let gdir = PathBuf::from(&game.install_dir);
    fs::create_dir_all(gdir.join("BepInEx")).unwrap();
    fs::write(
        gdir.join("BepInEx").join("LogOutput.log"),
        "[Info   :   BepInEx] Loading [CoolMod 1.0]\n[Error  :   BepInEx] Could not load [CoolMod 1.0] because it has missing dependencies: HarmonyX (v2.9 or newer)\n[Warning: Other] Patch conflict: method already registered by AnotherMod\n[Info] all good\n",
    )
    .unwrap();
    fs::create_dir_all(gdir.join("red4ext").join("logs")).unwrap();
    fs::write(gdir.join("red4ext").join("logs").join("red4ext.log"), "[error] ArchiveXL.dll is incompatible with game version 2.3\n").unwrap();
    let findings = logs::analyze(&gdir);
    for f in &findings {
        println!("{} | {} | {} | {}", f.severity, f.file, f.title, f.line);
    }
    assert!(findings.iter().any(|f| f.title == "Eksik bağımlılık"));
    assert!(findings.iter().any(|f| f.title == "Mod çakışması"));
    assert!(findings.iter().any(|f| f.title == "Sürüm uyumsuzluğu"));
    assert_eq!(findings.len(), 3);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn fps_statistics() {
    // 990 frames at 10 ms and 10 frames at 50 ms.
    let mut ft = vec![10.0f32; 990];
    ft.extend(vec![50.0f32; 10]);
    let s = benchmark::fps_stats(&ft).unwrap();
    println!("{s:?}");
    assert!((s.avg - 1000.0 * 1000.0 / (9900.0 + 500.0)).abs() < 0.1);
    assert!((s.low1 - 20.0).abs() < 0.1, "1% low = the ten 50 ms frames");
    assert!((s.min - 20.0).abs() < 0.1 && (s.max - 100.0).abs() < 0.1);
    assert!(benchmark::fps_stats(&[16.6; 5]).is_none());
}

#[test]
fn bridge_connects_unelevated() {
    let exe = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/resources/bridge/PcmBridge.exe"));
    if !exe.is_file() {
        println!("bridge not built, skipping");
        return;
    }
    let b = bridge::Bridge::new();
    b.start(Some(exe), false, false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(40);
    while !b.is_running() && Instant::now() < deadline {
        let s = b.state();
        assert_ne!(s.status, "error", "{:?}", s.message);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(b.is_running(), "bridge did not connect");
    let t = Instant::now();
    let poll = b.poll().expect("first poll");
    println!("first poll took {:?}", t.elapsed());
    std::thread::sleep(Duration::from_millis(1000));
    let t = Instant::now();
    let poll2 = b.poll().expect("second poll");
    println!("second poll took {:?}", t.elapsed());
    println!(
        "sensors={} controls={} fpsAvailable={} ec={:?} ecEnabled={} msg={:?}",
        poll2.sensors.len(), poll2.controls.len(), poll2.fps_available, poll2.ec_backend, poll2.ec_enabled, poll2.message
    );
    let mut kinds: Vec<String> = poll2.sensors.iter().map(|s| format!("{}/{}", s.hardware_type, s.kind)).collect();
    kinds.sort();
    kinds.dedup();
    println!("{kinds:?}");
    for s in poll2.sensors.iter().filter(|s| s.kind == "Temperature" || s.kind == "Fan" || s.kind == "Power") {
        println!("  {:20} {:28} {:12} {:?}", s.hardware, s.name, s.kind, s.value);
    }
    assert!(!poll.sensors.is_empty());
    // Unknown fan ids are rejected, not crashed on.
    assert!(b.command("set /nope/control/0 50").is_err());
    assert!(b.is_running());
    b.stop();
    assert_eq!(b.state().status, "stopped");
}

#[test]
fn battery_reads_this_machine() {
    let all = battery::read_all();
    println!("{}", serde_json::to_string_pretty(&all).unwrap());
    // This must agree with the laptop check the hardware page already uses.
    assert_eq!(!all.is_empty(), hardware::detect().is_laptop, "battery list vs is_laptop");
    for b in &all {
        assert!(b.charge_pct.is_some_and(|c| (0.0..=100.0).contains(&c)), "charge %: {b:?}");
    }
}

fn raw_battery() -> battery::Raw {
    battery::Raw {
        chemistry: *b"LION",
        designed: 62_000,
        full: 49_600,
        cycle_count: 312,
        capacity: 24_800,
        voltage: 15_400,
        ..Default::default()
    }
}

#[test]
fn battery_derive_discharging() {
    let b = battery::derive(&battery::Raw { power_state: 0x2, rate: -12_400, ..raw_battery() });
    assert_eq!(b.state, "discharging");
    assert!(!b.on_ac);
    assert_eq!(b.health_pct, Some(80.0));
    assert_eq!(b.charge_pct, Some(50.0));
    assert_eq!(b.minutes_left, Some(120)); // 24.8 Wh at 12.4 W
    assert_eq!(b.cycle_count, Some(312));
    assert_eq!(b.chemistry, "LION");
}

#[test]
fn battery_derive_charging_full_and_unknowns() {
    let c = battery::derive(&battery::Raw { power_state: 0x1 | 0x4, rate: 24_800, ..raw_battery() });
    assert_eq!(c.state, "charging");
    assert_eq!(c.minutes_left, Some(60)); // 24.8 Wh missing at 24.8 W

    let full = battery::derive(&battery::Raw { power_state: 0x1, capacity: 49_600, rate: 0, ..raw_battery() });
    assert_eq!(full.state, "full");
    assert_eq!(full.minutes_left, None);

    // Plugged in but held below full (charge limit): not "full", no estimate.
    let held = battery::derive(&battery::Raw { power_state: 0x1, rate: 0, ..raw_battery() });
    assert_eq!(held.state, "idle");

    let unknown = battery::derive(&battery::Raw {
        designed: 0xFFFF_FFFF,
        cycle_count: 0,
        voltage: 0xFFFF_FFFF,
        rate: i32::MIN,
        power_state: 0x2,
        ..raw_battery()
    });
    assert_eq!(unknown.health_pct, None);
    assert_eq!(unknown.cycle_count, None);
    assert_eq!(unknown.voltage_mv, None);
    assert_eq!(unknown.rate_mw, None);
    assert_eq!(unknown.minutes_left, None);

    // Relative-capacity drivers: percentages only, no energy figures.
    let rel = battery::derive(&battery::Raw { capabilities: 0x4000_0000, designed: 100, full: 100, capacity: 40, ..raw_battery() });
    assert_eq!(rel.charge_pct, Some(40.0));
    assert_eq!(rel.full_mwh, None);
    assert_eq!(rel.health_pct, None);
}

#[test]
fn power_source_targets() {
    let cfg = state::PowerSourceConfig {
        enabled: true,
        ac_plan: winproc::PLAN_HIGH_PERFORMANCE.into(),
        battery_plan: "none".into(),
        ac_refresh_hz: 144,
        battery_refresh_hz: 60,
    };
    let ac = powersource::target(&cfg, true);
    assert_eq!(ac.plan, Some(winproc::PLAN_HIGH_PERFORMANCE));
    assert_eq!(ac.refresh_hz, Some(144));
    let bat = powersource::target(&cfg, false);
    assert_eq!(bat, powersource::Target { plan: None, refresh_hz: Some(60) });
    // Defaults leave everything alone.
    let defaults = state::PowerSourceConfig::default();
    let off = powersource::target(&defaults, false);
    assert_eq!(off, powersource::Target { plan: None, refresh_hz: None });
}

#[test]
fn new_installs_start_in_english_and_older_ones_stay_turkish() {
    assert_eq!(state::Settings::default().language, "en");
    let load = |json: &str| serde_json::from_str::<state::Settings>(json).unwrap().language;
    assert_eq!(load(r#"{"autoOptimize":false}"#), "tr", "file from before the option existed");
    assert_eq!(load(r#"{"language":"tr"}"#), "tr");
    assert_eq!(load(r#"{"language":"en"}"#), "en");
}

#[test]
fn a_new_install_asks_before_it_changes_anything() {
    let s = state::Settings::for_hardware(&hardware::detect());
    assert!(!s.welcomed, "the welcome screen is still to come");
    assert!(!s.auto_optimize, "game mode waits for a yes");
    assert!(!s.told_tray);
}

#[test]
fn an_older_settings_file_is_not_welcomed() {
    let s: state::Settings = serde_json::from_str(r#"{"gamePriority":"high"}"#).unwrap();
    assert!(s.welcomed && s.told_tray && s.auto_optimize);
}

#[test]
fn staying_in_the_tray_is_explained_once() {
    let mut s = state::Settings { told_tray: false, ..Default::default() };
    assert!(s.first_time_in_tray());
    assert!(!s.first_time_in_tray());
}

#[test]
fn power_source_settings_load_from_older_file() {
    // A settings.json written before this option existed must still load, with it off.
    let s: state::Settings = serde_json::from_str(r#"{"autoOptimize":false}"#).unwrap();
    assert!(!s.auto_optimize);
    assert_eq!(s.power_source, state::PowerSourceConfig::default());
    let s: state::Settings =
        serde_json::from_str(r#"{"powerSource":{"enabled":true,"batteryRefreshHz":60}}"#).unwrap();
    assert!(s.power_source.enabled);
    assert_eq!(s.power_source.battery_refresh_hz, 60);
    assert_eq!(s.power_source.ac_plan, "none");
}

#[test]
fn power_source_reads_this_machine() {
    println!("on AC: {:?}", powersource::on_ac());
    let hw = hardware::detect();
    let primary = hw.monitors.iter().find(|m| m.primary).expect("primary monitor");
    println!("primary: {} Hz, offers {:?}", primary.refresh_hz, primary.refresh_rates);
    assert!(primary.refresh_rates.contains(&primary.refresh_hz), "current rate must be in the list");
    // Asking for the rate it already runs at changes nothing.
    assert_eq!(powersource::set_primary_refresh(primary.refresh_hz), Ok(false));
    assert!(powersource::set_primary_refresh(7).is_err(), "unsupported rate must be refused");
    // No game session: the plan is not deferred.
    let mut opt = optimizer::Optimizer::default();
    assert!(!opt.defer_power_plan(winproc::PLAN_HIGH_PERFORMANCE, true, &temp("power-source")));
}

/// Really switches the primary display to its lowest rate and back (the screen blinks twice).
/// Run by hand: cargo test refresh_switch_round_trip -- --ignored --nocapture
#[test]
#[ignore]
fn refresh_switch_round_trip() {
    let hw = hardware::detect();
    let primary = hw.monitors.iter().find(|m| m.primary).unwrap();
    let low = *primary.refresh_rates.first().unwrap();
    let orig = primary.refresh_hz;
    println!("{orig} Hz -> {low} Hz -> {orig} Hz");
    let first = powersource::set_primary_refresh(low);
    std::thread::sleep(Duration::from_secs(2));
    let now = hardware::detect_monitors().into_iter().find(|m| m.primary).unwrap().refresh_hz;
    let back = powersource::set_primary_refresh(orig);
    assert_eq!(first, Ok(low != orig));
    assert_eq!(now, low);
    assert_eq!(back, Ok(low != orig));
}

#[test]
fn light_schedule_reasons() {
    use lightsched::{off_reason, LightSchedule, Probe};
    let p = |locked: bool, idle_secs: u32, minute_of_day: u32, in_game: bool| Probe { locked, idle_secs, minute_of_day, in_game };
    let none = LightSchedule::default();
    assert_eq!(off_reason(&none, &p(true, 99_999, 0, false)), None, "nothing enabled, nothing happens");

    let s = LightSchedule { off_when_locked: true, idle_minutes: 10, hours_enabled: true, off_from: "23:30".into(), off_to: "07:00".into() };
    assert_eq!(off_reason(&s, &p(true, 0, 12 * 60, false)), Some("locked"));
    assert_eq!(off_reason(&s, &p(false, 599, 12 * 60, false)), None);
    assert_eq!(off_reason(&s, &p(false, 600, 12 * 60, false)), Some("idle"));
    assert_eq!(off_reason(&s, &p(false, 3600, 12 * 60, true)), None, "a game is not idle");
    // Window across midnight.
    assert_eq!(off_reason(&s, &p(false, 0, 23 * 60 + 29, false)), None);
    assert_eq!(off_reason(&s, &p(false, 0, 23 * 60 + 30, false)), Some("hours"));
    assert_eq!(off_reason(&s, &p(false, 0, 3 * 60, false)), Some("hours"));
    assert_eq!(off_reason(&s, &p(false, 0, 7 * 60, false)), None, "end is exclusive");
    // Same-day window.
    assert!(lightsched::in_window(13 * 60, 9 * 60, 18 * 60));
    assert!(!lightsched::in_window(20 * 60, 9 * 60, 18 * 60));

    assert_eq!(lightsched::parse_hhmm("7:05"), Some(425));
    assert_eq!(lightsched::parse_hhmm("24:00"), None);
    assert!(lightsched::validate(&LightSchedule { hours_enabled: true, off_from: "25:00".into(), ..s.clone() }).is_err());
    assert!(lightsched::validate(&LightSchedule { hours_enabled: true, off_to: "23:30".into(), ..s.clone() }).is_err());
    assert!(lightsched::validate(&s).is_ok());
}

#[test]
fn light_schedule_probes_this_machine() {
    // Running unattended in a session: the user's desktop is the input desktop.
    assert!(lightsched::input_desktop_is_default() || !real_pc());
    let m = lightsched::minute_of_day();
    assert!(m < 24 * 60);
    println!("idle {} s, minute {m}", lightsched::idle_secs());
}

#[test]
fn lighting_saved_before_the_speed_setting_keeps_its_speed() {
    let old = r#"{"mode":"rainbow","r":1,"g":2,"b":3,"brightness":4}"#;
    let cfg: state::RgbConfig = serde_json::from_str(old).unwrap();
    assert_eq!(cfg.speed, crate::fade::SPEED_NORMAL);
    assert!(crate::check_rgb(&cfg).is_ok());
    for speed in [0, 6] {
        assert!(crate::check_rgb(&state::RgbConfig { speed, ..cfg.clone() }).is_err(), "{speed}");
    }
}

#[test]
fn breathing_command_and_turnaround() {
    let cfg = state::RgbConfig { mode: "breathing".into(), r: 200, g: 100, b: 0, brightness: 4, temp_stops: None, speed: 3 };
    assert_eq!(automation::rgb_command(&cfg, Some(90.0)), "breathe 200 100 0 4");
    let hi = [200.0, 100.0, 0.0];
    let lo = hi.map(|v: f32| (v * crate::fade::BREATH_LOW).round());
    let f = crate::fade::Fade { from: lo, to: hi, started: Instant::now(), ms: crate::fade::BREATH_MS };
    assert_eq!(f.at(Duration::from_millis(crate::fade::BREATH_MS)), (hi, true));
    let (mid, done) = f.at(Duration::from_millis(crate::fade::BREATH_MS / 2));
    assert!(!done && mid[0] > lo[0] && mid[0] < hi[0]);
}

#[test]
fn keyhook_decisions() {
    use crate::keyhook::{decide, Verdict, VK_LWIN, VK_RWIN};
    use std::collections::HashMap;
    assert_eq!(decide(VK_LWIN, false, true, None), Verdict::Swallow);
    assert_eq!(decide(VK_RWIN, false, true, None), Verdict::Swallow);
    assert_eq!(decide(VK_LWIN, false, false, None), Verdict::Pass);
    assert_eq!(decide(0x41, false, true, None), Verdict::Pass, "only the Windows keys");
    let map: HashMap<u32, u32> = [(0x14, 0x11), (0x5D, 0)].into(); // Caps Lock → Ctrl, Menu → nothing
    assert_eq!(decide(0x14, false, false, Some(&map)), Verdict::Replace(0x11));
    assert_eq!(decide(0x5D, false, false, Some(&map)), Verdict::Swallow);
    // What the app types itself is never touched again (no loops).
    assert_eq!(decide(0x14, true, true, Some(&map)), Verdict::Pass);
    assert_eq!(decide(VK_LWIN, true, true, None), Verdict::Pass);
}

#[test]
fn toast_switch_reads() {
    let v = crate::toasts::get();
    assert!(v == 0 || v == 1, "{v}");
}

#[test]
fn disk_health_this_machine() {
    let disks = crate::disks::read_all();
    println!("{}", serde_json::to_string_pretty(&disks).unwrap());
    assert!(!disks.is_empty() || !real_pc(), "at least the system drive");
    assert!(disks.iter().all(|d| !d.model.is_empty()));
}

#[test]
fn nvme_health_parse_and_judge() {
    let mut p = vec![0u8; 512];
    p[1..3].copy_from_slice(&(273u16 + 41).to_le_bytes()); // 41 °C
    p[3] = 100; // spare
    p[4] = 10; // threshold
    p[5] = 3; // % used
    p[48..56].copy_from_slice(&20_000_000u64.to_le_bytes()); // written: 20 M units = 10.24 TB
    p[128..136].copy_from_slice(&1234u64.to_le_bytes());
    p[144..152].copy_from_slice(&7u64.to_le_bytes());
    let h = crate::disks::parse_nvme_health(&p).unwrap();
    assert!((h.temp_c.unwrap() - 40.85).abs() < 0.01);
    assert_eq!((h.power_on_hours, h.unsafe_shutdowns, h.percentage_used), (1234, 7, 3));
    assert!((h.data_written_gb - 10_240.0).abs() < 0.01);
    assert_eq!(crate::disks::judge(&h).0, "good");
    let worn = crate::disks::NvmeHealth { percentage_used: 85, ..h.clone() };
    assert_eq!(crate::disks::judge(&worn).0, "warning");
    let failing = crate::disks::NvmeHealth { critical_warning: 0x04, media_errors: 2, ..h };
    let (v, notes) = crate::disks::judge(&failing);
    assert_eq!(v, "bad");
    assert_eq!(notes.len(), 2, "{notes:?}");
}

#[test]
fn network_reads_this_machine() {
    let first = crate::net::adapters();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let snap = crate::net::snapshot("127.0.0.1", false, None);
    println!("{}", serde_json::to_string_pretty(&snap).unwrap());
    assert!(!first.is_empty() || !real_pc(), "at least one physical adapter");
    assert!(snap.adapters.iter().filter(|a| a.connected).all(|a| a.rx_bps.is_some()), "rates on the second reading");
    assert!(snap.ping_ms.is_some(), "loopback answers");
    assert!(crate::net::ping("bu-ad-yok.invalid", 300).is_err());
    assert_eq!(crate::net::rate(100, 1100, 2.0), Some(500.0));
    assert_eq!(crate::net::rate(1100, 100, 2.0), None, "counter reset");
}

#[test]
fn color_ramp_build() {
    use crate::colorramp::{build, close, mode_scale};
    let neutral = build([1.0; 3], 1.0);
    assert_eq!(neutral[2][255], 65535);
    assert_eq!(neutral[0][128], 128 * 257);
    let warm = build(mode_scale("warm").unwrap(), 1.0);
    assert_eq!(warm[0][255], 65535, "red untouched");
    assert!(warm[2][255] < 46_000, "blue down");
    let half = build(mode_scale("warm").unwrap(), 0.5);
    assert!(half[2][255] > warm[2][255] && half[2][255] < 65535);
    assert!(close(&neutral, &build([1.0; 3], 0.3)));
    assert!(!close(&neutral, &warm));
    assert!(mode_scale("nope").is_none());
}

/// Changes the real screen's colours for a moment: `cargo test color_ramp_probe -- --ignored --nocapture`
/// Shows the moving lighting modes on the real lights, to be judged by eye: a chip can accept
/// every command and still show nothing. Choose the colour cycle in the running app first,
/// it is the one mode the app does not send again.
#[test]
#[ignore]
fn live_lights() {
    let b = bridge::Bridge::new();
    b.start(Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/resources/bridge/PcmBridge.exe"))), false, false).unwrap();
    assert!(crate::util::wait_until(Duration::from_secs(40), || b.is_running()), "{:?}", b.state().message);
    println!("own lighting connection: {}", b.has_light_line());
    let lights = crate::fade::Lighting::new(b.clone());
    let cfg = state::RgbConfig { mode: "temperature".into(), r: 0, g: 0, b: 0, brightness: 10, temp_stops: None, speed: 3 };
    for _ in 0..3 {
        lights.breathe([255, 0, 120], 10, 3);
        for _ in 0..15 {
            b.poll();
            std::thread::sleep(Duration::from_secs(1));
        }
        // As if the PC warmed up from 40 to 90 degrees.
        for i in 0..20 {
            b.poll();
            let (r, g, bl) = crate::automation::temperature_target(&cfg, Some(40.0 + i as f32 * 2.6));
            lights.fade_to([r, g, bl], 10, 3);
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    lights.send_now("rgb 0 180 255 10 0", None).unwrap();
    b.stop();
}

#[test]
#[ignore]
fn color_ramp_probe() {
    let before = crate::colorramp::current();
    for m in ["reading", "warm", "night"] {
        let r = crate::colorramp::apply(m);
        println!("{m}: {:?}", r.as_ref().map(|a| a.strength));
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
    crate::colorramp::reset();
    let after = crate::colorramp::current().unwrap();
    assert!(crate::colorramp::close(&after, &crate::colorramp::build([1.0; 3], 1.0)));
    println!("before was neutral: {:?}", before.map(|b| crate::colorramp::close(&b, &crate::colorramp::build([1.0; 3], 1.0))));
}

#[test]
fn macros_match_validate_and_type() {
    use crate::keyhook::*;
    let json = r#"{"remapsEnabled":true,"remaps":[{"from":20,"to":17}],"macrosEnabled":true,
        "macros":[{"id":"a","name":"Selam","vk":112,"mods":3,"steps":[
            {"kind":"text","text":"gg ğş"},{"kind":"delay","ms":50},{"kind":"key","vk":13}]}]}"#;
    let c: KeysConfig = serde_json::from_str(json).unwrap();
    validate(&c).unwrap();
    assert_eq!(c.macros[0].steps[2], MacroStep::Key { vk: 13, mods: 0 });
    assert_eq!(match_macro(112, MOD_CTRL | MOD_ALT, &c.macros), Some(0));
    assert_eq!(match_macro(112, MOD_CTRL, &c.macros), None, "modifiers must match exactly");
    // Text: a down and an up per UTF-16 unit; Ctrl+Shift+Esc: 3 downs + 3 ups.
    assert_eq!(step_inputs(&c.macros[0].steps[0]).len(), 10);
    assert_eq!(step_inputs(&MacroStep::Key { vk: 0x1B, mods: MOD_CTRL | MOD_SHIFT }).len(), 6);
    assert!(step_inputs(&MacroStep::Delay { ms: 5 }).is_empty());

    let mut bad = c.clone();
    bad.macros[0].vk = 0x11; // Ctrl alone is not a hotkey
    assert!(validate(&bad).is_err());
    let mut bad = c.clone();
    bad.macros.push(Macro { id: "b".into(), name: "İkinci".into(), ..c.macros[0].clone() });
    assert!(validate(&bad).unwrap_err().contains("başka bir makroda"));
    let mut bad = c.clone();
    bad.remaps.push(KeyRemap { from: 20, to: 0 });
    assert!(validate(&bad).is_err());
    let mut bad = c;
    bad.macros[0].steps = vec![MacroStep::Delay { ms: 60_000 }];
    assert!(validate(&bad).is_err());
}

#[test]
fn drivers_and_bios() {
    use crate::drivers::*;
    assert_eq!(iso_date("11-7-2026").as_deref(), Some("2026-11-07"));
    assert_eq!(iso_date("08/24/2022").as_deref(), Some("2022-08-24"));
    assert_eq!(iso_date("13-1-2020"), None);
    assert_eq!(iso_date(""), None);
    assert_eq!(filetime_date(132_997_248_000_000_000).as_deref(), Some("2022-06-15"));
    assert_eq!(filetime_date(0), None);
    assert!(keep("gpu", "pci\\ven_10de&dev_2520", "NVIDIA"));
    assert!(!keep("net", "ms_sstpminiport", "Microsoft"));
    assert!(!keep("chipset", "PCI\\VEN_8086&DEV_51E0", "Microsoft"));
    assert!(keep("chipset", "PCI\\VEN_8086&DEV_51E0", "Intel"));
    assert_eq!(vendor_page("NVIDIA Corporation"), Some("https://www.nvidia.com/tr-tr/drivers/"));
    assert_eq!(maker_page("MONSTER"), Some("https://www.monsternotebook.com.tr/"));
    assert_eq!(maker_page("Micro-Star International Co., Ltd."), Some("https://www.msi.com/support/"));
    assert_eq!(maker_page("HPE Something"), None, "word match, not substring");
    assert!(is_known_url("https://www.amd.com/en/support/download/drivers.html"));
    assert!(!is_known_url("https://evil.example/"));

    let info = read();
    println!("{}", serde_json::to_string_pretty(&info).unwrap());
    assert!(!info.bios_version.is_empty());
    assert!(info.drivers.iter().any(|d| d.category == "gpu") || !real_pc());
}

#[test]
fn panel_layout_defaults_and_checks() {
    use crate::state::{PanelLayout, PanelWidget};
    let d = PanelLayout::default();
    d.validate().unwrap();
    // An older settings file has no layout: the default panel comes back.
    let s: crate::state::Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(s.panel_layout, d);
    let mut bad = d.clone();
    bad.widgets.push(PanelWidget { id: "cpu".into(), w: 1, h: 1 });
    assert!(bad.validate().is_err(), "duplicate");
    let mut bad = d.clone();
    bad.widgets[0].id = "weather".into();
    assert!(bad.validate().is_err(), "unknown id");
    let mut bad = d;
    bad.columns = 0;
    assert!(bad.validate().is_err());
}

#[test]
fn net_rules_validate_and_lines() {
    use crate::netrules::{lines, validate, NetRule};
    let q = NetRule { app: "steam.exe".into(), upload_kbps: Some(2000), ..Default::default() };
    let b = NetRule { app: "Discord.exe".into(), path: "C:\\Users\\x\\AppData\\Local\\Discord\\Discord.exe".into(), blocked: true, in_game_only: true, ..Default::default() };
    assert!(validate(&[q.clone(), b.clone()]).is_ok());
    // Only the always-on rule outside a game; both inside one, in a stable order.
    assert_eq!(lines(&[q.clone(), b.clone()], false), "q\tsteam.exe\t2000000");
    assert_eq!(lines(&[b.clone(), q.clone()], true), "b\tC:\\Users\\x\\AppData\\Local\\Discord\\Discord.exe\nq\tsteam.exe\t2000000");
    assert_eq!(lines(&[], true), "");
    // Refused: duplicates, bad names, our own / Windows processes, limits out of range, blocking without a path.
    assert!(validate(&[q.clone(), NetRule { app: "STEAM.EXE".into(), ..Default::default() }]).is_err());
    assert!(validate(&[NetRule { app: "a;b.exe".into(), ..Default::default() }]).is_err());
    assert!(validate(&[NetRule { app: "steam".into(), ..Default::default() }]).is_err());
    assert!(validate(&[NetRule { app: "svchost.exe".into(), upload_kbps: Some(100), ..Default::default() }]).is_err());
    assert!(validate(&[NetRule { app: "pc-monitor.exe".into(), blocked: true, ..Default::default() }]).is_err());
    assert!(validate(&[NetRule { upload_kbps: Some(10), ..q.clone() }]).is_err());
    assert!(validate(&[NetRule { blocked: true, ..q.clone() }]).is_err());
    assert!(validate(&[NetRule { path: "C:\\Windows\\System32\\x.exe".into(), app: "x.exe".into(), ..b.clone() }]).is_err());
    assert!(validate(&[NetRule { path: "C:\\other\\name.exe".into(), ..b }]).is_err());
}

#[test]
fn base64_matches_reference() {
    use crate::bridge::b64;
    assert_eq!(b64(b""), "");
    assert_eq!(b64(b"f"), "Zg==");
    assert_eq!(b64(b"fo"), "Zm8=");
    assert_eq!(b64(b"foo"), "Zm9v");
    assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    assert_eq!(b64("q\tşç.exe\t8000".as_bytes()), "cQnFn8OnLmV4ZQk4MDAw");
}

#[test]
fn wifi_names_and_bands() {
    use crate::net::{wifi_band, wifi_standard};
    assert_eq!(wifi_standard(10), Some("Wi-Fi 6 (802.11ax)"));
    assert_eq!(wifi_standard(99), None);
    assert_eq!(wifi_band(Some(2_437_000), Some(6)), Some("2.4 GHz"));
    assert_eq!(wifi_band(Some(5_180_000), Some(36)), Some("5 GHz"));
    assert_eq!(wifi_band(Some(5_975_000), Some(5)), Some("6 GHz"));
    assert_eq!(wifi_band(None, Some(11)), Some("2.4 GHz"));
    assert_eq!(wifi_band(None, Some(149)), Some("5 GHz"));
    assert_eq!(wifi_band(Some(0), None), None);
}

#[test]
fn wifi_reads_this_machine() {
    // Off by default, and without it nothing guarded by the location permission is read.
    assert!(!state::Settings::default().wifi_details);
    if let Some(w) = crate::net::wifi(false) {
        assert!(w.ssid.is_none() && w.standard.is_none() && w.rx_mbps.is_none() && !w.location_blocked);
    }
    // On a PC with Wi-Fi: print what Windows hands out.
    let w = crate::net::wifi(true);
    println!("{w:#?}");
    if let Some(w) = w {
        assert!(!w.adapter.is_empty());
        if !w.location_blocked {
            assert!(w.signal.is_some());
        }
    }
}

#[test]
fn unreadable_state_file_falls_back_to_backup() {
    use crate::util::{load_json, repair_json, save_json_backed};
    let dir = temp("repair");
    let path = dir.join("settings.json");
    type V = Vec<u32>;

    // Missing: a fresh start, nothing to report.
    assert_eq!(repair_json::<V>(&path), None);

    // A good file from before backups existed gets one.
    fs::write(&path, "[1,2]").unwrap();
    assert_eq!(repair_json::<V>(&path), None);
    assert_eq!(load_json::<V>(&dir.join("settings.bak.json")), Some(vec![1, 2]));

    // Cut short, empty and zero-filled (what a power cut leaves): the last saved state returns.
    save_json_backed(&path, &vec![1u32, 2, 3]).unwrap();
    for bad in [&b"[1,2"[..], b"", &[0u8; 64]] {
        fs::write(&path, bad).unwrap();
        let p = repair_json::<V>(&path).expect("reported");
        assert!(p.restored);
        assert_eq!(p.file, "settings.json");
        assert_eq!(fs::read(p.saved_as.unwrap()).unwrap(), bad);
        assert_eq!(load_json::<V>(&path), Some(vec![1, 2, 3]));
        assert_eq!(repair_json::<V>(&path), None);
        std::thread::sleep(Duration::from_millis(3));
    }

    // Both copies bad: reported once, the file is kept, and the next start is a fresh one.
    fs::write(&path, "x").unwrap();
    fs::write(dir.join("settings.bak.json"), "y").unwrap();
    let p = repair_json::<V>(&path).expect("reported");
    assert!(!p.restored);
    assert_eq!(fs::read(p.saved_as.unwrap()).unwrap(), b"x");
    assert!(!path.exists());
    assert_eq!(repair_json::<V>(&path), None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bridge_connections_parse_with_and_without_the_list() {
    use crate::bridge::Poll;
    let p: Poll = serde_json::from_str(
        r#"{"netApps":[{"pid":7,"name":"a.exe","connsTotal":61,"conns":[
            {"addr":"2001:db8::1","host":"cdn.example","port":443,"proto":"udp","public":true,"rxBps":12.5,"txBps":0,"rxTotal":5000000000,"txTotal":3}]}]}"#,
    )
    .unwrap();
    let a = &p.net_apps[0];
    assert_eq!((a.conns_total, a.conns.len()), (61, 1));
    assert_eq!(a.conns[0].host.as_deref(), Some("cdn.example"));
    assert_eq!((a.conns[0].port, a.conns[0].rx_total, a.conns[0].public), (443, 5_000_000_000, true));

    // A bridge from before the list existed.
    let p: Poll = serde_json::from_str(r#"{"netApps":[{"pid":7,"name":"a.exe"}]}"#).unwrap();
    assert!(p.net_apps[0].conns.is_empty());
}

/// An app with three games in its library, for sessions made of invented processes.
fn app_with_games(settings: state::Settings, dir: &str) -> state::AppState {
    use std::sync::Mutex;
    let bridge = bridge::Bridge::new();
    let game = |id: &str, dir: &str| Game {
        id: id.into(),
        name: id.into(),
        source: "steam".into(),
        install_dir: dir.into(),
        exe: None,
        running: false,
    };
    state::AppState {
        lighting: crate::fade::Lighting::new(bridge.clone()),
        hardware: hardware::detect(),
        data_dir: temp(dir),
        bridge_exe: None,
        settings: Mutex::new(settings),
        history: Default::default(),
        bridge,
        games: Mutex::new(vec![game("always-on", "Z:\\lib\\always"), game("played", "Z:\\lib\\played"), game("other", "Z:\\lib\\other")]),
        optimizer: Default::default(),
        fan_curves: Default::default(),
        benchmark: Mutex::new(None),
        procs: Default::default(),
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
    }
}

/// Settings under which a game session leaves the real machine alone: no plan, no priorities,
/// no pinning, no muting.
fn harmless_session() -> state::Settings {
    state::Settings {
        auto_optimize: true,
        power_plan_on_game: "none".into(),
        game_priority: "normal".into(),
        background_priority: "normal".into(),
        pin_game_to_preferred: false,
        pin_background: false,
        mute_notifications_in_game: false,
        background_apps: vec![],
        ..Default::default()
    }
}

/// A program from the library that is always running (Wallpaper Engine) must not keep the
/// session from the game that is actually being played.
#[test]
fn game_session_follows_the_game_in_front() {
    let st = app_with_games(harmless_session(), "game-session");
    // Process ids far above anything Windows hands out.
    let (always, played, other, desktop) = (4_000_000_001u32, 4_000_000_002u32, 4_000_000_003u32, 4_000_000_009u32);
    let snap = |pid: u32, exe: &str, start_time: u64| state::ProcSnap {
        pid,
        name: exe.rsplit('\\').next().unwrap().into(),
        exe: Some(PathBuf::from(exe)),
        cpu: 0.0,
        mem_mb: 0.0,
        start_time,
    };
    let a = || snap(always, "Z:\\lib\\always\\a.exe", 100);
    let p = || snap(played, "Z:\\lib\\played\\p.exe", 200);
    let o = || snap(other, "Z:\\lib\\other\\o.exe", 300);
    let active = || st.optimizer.lock().unwrap().active_game().map(|g| g.0);

    optimizer::tick_with(&st, &[a()], Some(desktop));
    assert_eq!(active().as_deref(), Some("always-on"));
    // The real game starts and comes to the front: the session moves to it.
    optimizer::tick_with(&st, &[a(), p()], Some(played));
    assert_eq!(active().as_deref(), Some("played"));
    // Alt-tab to the desktop keeps it.
    optimizer::tick_with(&st, &[a(), p()], Some(desktop));
    assert_eq!(active().as_deref(), Some("played"));
    // The game closes: after the grace period the session ends and what still runs may take over.
    for _ in 0..4 {
        optimizer::tick_with(&st, &[a()], Some(desktop));
    }
    assert_eq!(active().as_deref(), Some("always-on"));
    for _ in 0..4 {
        optimizer::tick_with(&st, &[], Some(desktop));
    }
    assert_eq!(active(), None);
    // Two already running and neither in front (app started mid-game): the newest one.
    optimizer::tick_with(&st, &[a(), p(), o()], None);
    assert_eq!(active().as_deref(), Some("other"));
}

/// A profile chosen during a game sets the fans' usual preset at once; the plan the game holds
/// changes when the game ends. The game's plan is the one in use anyway, so nothing really switches.
#[test]
fn profile_chosen_during_a_game_waits_with_the_power_plan() {
    use std::cell::RefCell;
    let in_use = winproc::active_power_plan().unwrap();
    let st = app_with_games(state::Settings { power_plan_on_game: in_use.clone(), ..harmless_session() }, "quick-profile");
    {
        let mut s = st.settings.lock().unwrap();
        s.quick_profiles.silent.power_plan = "quiet-plan".into();
        s.quick_profiles.balanced.power_plan = in_use.clone();
        s.quick_profiles.performance.power_plan = "gone-plan".into();
        s.quick_profiles.silent.brightness.insert("one".into(), 30);
        s.quick_profiles.silent.rgb = Some(state::RgbConfig { mode: "off".into(), r: 0, g: 0, b: 0, brightness: 0, temp_stops: None, speed: 3 });
    }
    let available = [in_use.clone(), "quiet-plan".to_string()];
    let switched = RefCell::new(Vec::<String>::new());
    let choose = |id: &str| {
        crate::quickprofile::choose(&st, id, &available, |plan| {
            switched.borrow_mut().push(plan.into());
            Ok(())
        })
    };
    let usual = || st.optimizer.lock().unwrap().usual_power_plan(Some(in_use.clone()));

    // No game: everything at once, and it is written down. Its lights replace "lights off".
    st.settings.lock().unwrap().lights_off = true;
    choose("silent").unwrap();
    assert!(!st.settings.lock().unwrap().lights_off);
    assert_eq!(switched.take(), ["quiet-plan"]);
    let s = st.settings.lock().unwrap().clone();
    assert_eq!((s.quick_profiles.chosen.as_str(), s.fan_preset.as_str()), ("silent", "silent"));
    assert_eq!(s.rgb, s.quick_profiles.silent.rgb);
    let on_disk: state::Settings = serde_json::from_str(&std::fs::read_to_string(st.data_dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(on_disk.fan_preset, "silent");
    assert_eq!(st.brightness.waiting(), s.quick_profiles.silent.brightness, "the monitors are told by their own thread");
    // A plan this computer lacks is left out, and lights nobody asked for stay.
    st.settings.lock().unwrap().lights_off = true;
    choose("performance").unwrap();
    assert!(std::mem::take(&mut st.settings.lock().unwrap().lights_off));
    assert!(switched.take().is_empty());
    assert_eq!(st.settings.lock().unwrap().rgb, s.rgb);
    assert!(choose("turbo").is_err());

    // During a game that has its own plan.
    let played = state::ProcSnap { pid: 4_000_000_002, name: "p.exe".into(), exe: Some("Z:\\lib\\played\\p.exe".into()), cpu: 0.0, mem_mb: 0.0, start_time: 200 };
    optimizer::tick_with(&st, &[played], Some(4_000_000_002));
    assert_eq!(usual(), Some(in_use.clone()));
    choose("silent").unwrap();
    assert!(switched.take().is_empty(), "the game keeps its plan");
    assert_eq!(usual().as_deref(), Some("quiet-plan"));
    assert_eq!(st.settings.lock().unwrap().fan_preset, "silent");
    // Back to the plan in use before the game ends, so that the end switches nothing here.
    choose("balanced").unwrap();
    assert_eq!(usual(), Some(in_use.clone()));
    for _ in 0..4 {
        optimizer::tick_with(&st, &[], None);
    }
    assert_eq!(winproc::active_power_plan(), Some(in_use));
}

#[test]
fn editing_the_active_profile_acts_at_once() {
    use crate::quickprofile::{choose, edit, Profile};
    let st = app_with_games(harmless_session(), "quick-profile-edit");
    let available = [winproc::PLAN_BALANCED.to_string(), winproc::PLAN_HIGH_PERFORMANCE.to_string()];
    let in_use = std::cell::RefCell::new(winproc::PLAN_BALANCED.to_string());
    let set = |plan: &str| {
        *in_use.borrow_mut() = plan.to_string();
        Ok(())
    };
    let profile = |fans: &str, plan: &str| Profile { fan_preset: fans.into(), power_plan: plan.into(), rgb: None, brightness: Default::default() };
    let change = |id: &str, p: Profile| {
        let now = in_use.borrow().clone();
        edit(&st, id, p, Some(now), &available, set)
    };
    let fans = || st.settings.lock().unwrap().fan_preset.clone();

    choose(&st, "silent", &available, set).unwrap();
    // Another profile: only stored.
    change("performance", profile("max", winproc::PLAN_HIGH_PERFORMANCE)).unwrap();
    assert_eq!((fans().as_str(), in_use.borrow().as_str()), ("silent", winproc::PLAN_BALANCED));
    assert_eq!(st.settings.lock().unwrap().quick_profiles.performance.fan_preset, "max");
    // The active one: in use straight away.
    change("silent", profile("balanced", winproc::PLAN_HIGH_PERFORMANCE)).unwrap();
    assert_eq!((fans().as_str(), in_use.borrow().as_str()), ("balanced", winproc::PLAN_HIGH_PERFORMANCE));
    // Chosen, but the fans were changed by hand since: not active any more, only stored.
    st.settings.lock().unwrap().fan_preset = "max".into();
    change("silent", profile("silent", "none")).unwrap();
    assert_eq!(fans(), "max");
    let on_disk: state::Settings = serde_json::from_str(&std::fs::read_to_string(st.data_dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(on_disk.quick_profiles.silent, profile("silent", "none"));
    assert!(change("silent", profile("turbo", "none")).is_err() && change("turbo", Profile::default()).is_err());
    assert_eq!(st.settings.lock().unwrap().quick_profiles.silent, profile("silent", "none"));
}

#[test]
fn bridge_summary_says_why_it_is_not_working() {
    let b = bridge::Bridge::new();
    let s = b.summary();
    assert_eq!((s.status.as_str(), s.elevated, s.message), ("stopped", false, None));
    assert!(b.start(None, true, false).is_err());
    let s = b.summary();
    assert_eq!(s.status, "missing");
    assert!(s.message.unwrap().contains("PcmBridge.exe"));
}

/// Asked every two seconds by every page, so it must not carry the sensors along.
#[test]
fn bridge_summary_stays_small() {
    let json = serde_json::to_value(bridge::Bridge::new().summary()).unwrap();
    let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["elevated", "message", "status"]);
}

/// Without administrator rights the processor's temperature reads 0. Taken as real it would
/// be shown as 0 degrees and hold a fan curve at its lowest speed.
#[test]
fn an_unreadable_processor_temperature_is_not_zero() {
    let read = |hw: &str, kind: &str, value: f32| bridge::Sensor { hardware_type: hw.into(), kind: kind.into(), value: Some(value), ..Default::default() };
    let mut s = [read("Cpu", "Temperature", 0.0), read("Cpu", "Temperature", 41.5), read("Cpu", "Load", 0.0), read("SuperIO", "Fan", 0.0)];
    bridge::drop_unread(&mut s);
    assert_eq!(s.map(|s| s.value), [None, Some(41.5), Some(0.0), Some(0.0)]);
}

/// The overlay is put on the nth monitor Windows counts, so the list to choose from has to
/// be in that order; and every monitor in it goes by its own name.
#[test]
fn monitors_are_listed_as_the_overlay_counts_them() {
    let list = hardware::detect_monitors();
    println!("{:?}", list.iter().map(|m| &m.name).collect::<Vec<_>>());
    assert_eq!(list.iter().map(|m| m.primary).collect::<Vec<_>>(), crate::ddc::screens().iter().map(|s| s.primary).collect::<Vec<_>>());
    assert_eq!(list.iter().map(|m| m.name.clone()).collect::<Vec<_>>(), crate::ddc::screens().iter().map(|s| s.name.clone()).collect::<Vec<_>>());
    assert!(list.iter().all(|m| !m.name.contains("Generic") && m.width > 0));
    assert!(!real_pc() || list.iter().filter(|m| m.primary).count() == 1);
}
