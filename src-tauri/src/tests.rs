//! Integration-style tests that run against the real machine and a temp directory.

use crate::games::Game;
use crate::{benchmark, bridge, games, gpu, hardware, logs, profiles, winproc};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pcm-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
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
    assert!(!hw.monitors.is_empty());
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
    if !gpus.is_empty() {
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
