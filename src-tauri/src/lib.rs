mod automation;
mod battery;
mod disks;
mod drivers;
mod errlog;
mod backup;
mod benchmark;
mod bridge;
mod cooling;
mod colorramp;
mod fade;
mod games;
mod gpu;
mod hardware;
mod i18n;
mod keyhook;
mod lightsched;
mod logs;
mod net;
mod netrules;
mod newapps;
mod optimizer;
mod overlay;
mod playfps;
mod powersource;
mod profiles;
mod rivals;
mod sensorlog;
mod sessions;
mod state;
mod telemetry;
mod toasts;
mod update;
mod util;
mod winproc;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_automation;

use state::{AppState, FanCurve, RgbConfig, Settings};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem, Submenu};
use tauri_plugin_autostart::ManagerExt;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

type S<'a> = State<'a, Arc<AppState>>;
type R<T> = Result<T, String>;

// ---------- hardware + telemetry ----------

// ---------- error log ----------

/// An error in one of the windows, for the log file.
#[tauri::command]
fn log_ui_error(message: String) {
    errlog::error(format!("arayüz: {message}"));
}

#[tauri::command]
fn open_log_folder(state: S) -> R<()> {
    let dir = errlog::dir(&state.data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    util::open_in_explorer(&dir)
}

// ---------- play history, cooling health, new apps ----------

#[tauri::command]
async fn list_sessions(state: S<'_>) -> R<Vec<sessions::Listed>> {
    let dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || sessions::list(&dir)).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn get_session(state: S, id: String) -> R<sessions::Session> {
    sessions::get(&state.data_dir, &id)
}

#[tauri::command]
fn delete_session(state: S, id: String) -> R<()> {
    sessions::delete(&state.data_dir, &id)
}

fn today() -> u32 {
    cooling::day_of(util::now_ms(), sensorlog::local_offset_ms())
}

#[tauri::command]
fn get_cooling(state: S) -> Vec<cooling::PartHealth> {
    let c = state.cooling.lock().unwrap();
    [cooling::Part::Cpu, cooling::Part::Gpu].map(|p| c.health(p, today())).to_vec()
}

/// The user cleaned the cooler: start over with a new normal.
#[tauri::command]
fn restart_cooling(state: S, part: cooling::Part) {
    state.cooling.lock().unwrap().restart(part, today());
}

#[tauri::command]
fn get_new_apps(state: S) -> newapps::NewAppsView {
    state.new_apps.lock().unwrap().view(util::now_ms())
}

#[tauri::command]
fn dismiss_new_apps(state: S, name: Option<String>) {
    state.new_apps.lock().unwrap().dismiss(name.as_deref());
}

// ---------- sensor log ----------

#[tauri::command]
fn open_sensor_log_folder(state: S) -> R<()> {
    let dir = sensorlog::dir(&state.data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    util::open_in_explorer(&dir)
}

/// Writes the in-memory history (last 5 minutes) to a CSV and returns its path.
#[tauri::command]
fn export_telemetry(state: S) -> R<String> {
    let samples: Vec<_> = state.history.lock().unwrap().iter().cloned().collect();
    sensorlog::export(&state.data_dir, &samples).map(|p| p.to_string_lossy().to_string())
}

// ---------- update check ----------

/// Name of the game whose exclusive fullscreen hides the OSD, if any.
#[tauri::command]
fn get_osd_blocked() -> Option<String> {
    overlay::blocked()
}

#[tauri::command]
fn dismiss_osd_blocked() {
    overlay::dismiss_blocked();
}

#[tauri::command]
fn get_load_problems(state: S) -> Vec<util::LoadProblem> {
    state.load_problems.lock().unwrap().clone()
}

#[tauri::command]
fn dismiss_load_problems(state: S) {
    state.load_problems.lock().unwrap().clear();
}

#[tauri::command]
async fn check_update() -> R<Option<update::UpdateInfo>> {
    tauri::async_runtime::spawn_blocking(update::check).await.map_err(|e| e.to_string())?
}

/// Downloads the newest release, checks it, hands over to its installer and closes the app;
/// the new version starts by itself.
#[tauri::command]
async fn install_update(app: AppHandle) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Arc<AppState>>().inner().clone();
        let busy = || state.optimizer.lock().unwrap().active_game().map(|(_, name, _)| format!("{name} açıkken güncelleme kurulmaz; önce oyunu kapatın"));
        if let Some(e) = busy() {
            return Err(e);
        }
        let ready = update::download(&state.data_dir, &|p| {
            let _ = app.emit("update-progress", p);
        })?;
        // The download may have taken a while.
        if let Some(e) = busy() {
            return Err(e);
        }
        shut_down(&app);
        if !bridge::wait_gone(std::time::Duration::from_secs(15)) {
            return Err("Sensör köprüsü kapanmadı; güncelleme kurulmadı. Uygulamayı kapatıp yeniden deneyin.".into());
        }
        update::install(&ready, &state.data_dir)?;
        app.exit(0);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn take_update_outcome() -> Option<update::Outcome> {
    update::take_outcome()
}

// ---------- other programs on the same lights / fans ----------

#[tauri::command]
fn get_rivals(state: S) -> Vec<rivals::Rival> {
    state.conflicts.lock().unwrap().view()
}

#[tauri::command]
fn dismiss_rival(state: S, id: String) {
    state.conflicts.lock().unwrap().close(&id);
}

#[tauri::command]
fn open_release_page(url: String) -> R<()> {
    update::open_release_page(&url)
}

#[tauri::command]
async fn get_firmware() -> R<drivers::FirmwareInfo> {
    tauri::async_runtime::spawn_blocking(drivers::read).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn open_vendor_page(url: String) -> R<()> {
    drivers::open(&url)
}

#[tauri::command]
fn get_hardware(state: S) -> hardware::HardwareProfile {
    state.hardware.clone()
}

#[tauri::command]
fn get_history(state: S) -> Vec<telemetry::TelemetrySample> {
    state.history.lock().unwrap().iter().cloned().collect()
}

// ---------- battery ----------

#[tauri::command]
fn get_batteries() -> Vec<battery::BatteryInfo> {
    battery::read_all()
}

#[tauri::command]
async fn get_disk_health() -> R<Vec<disks::DiskHealth>> {
    tauri::async_runtime::spawn_blocking(disks::read_all).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn get_color_mode() -> colorramp::ColorModeStatus {
    colorramp::KEEPER.lock().unwrap().status()
}

#[tauri::command]
async fn get_network(state: S<'_>) -> R<net::NetSnapshot> {
    let (host, wifi_details) = {
        let s = state.settings.lock().unwrap();
        (s.ping_host.clone(), s.wifi_details)
    };
    let game = running_game(&state).map(|(name, pids)| (name, pids, state.bridge.net().apps));
    tauri::async_runtime::spawn_blocking(move || net::snapshot(&host, wifi_details, game)).await.map_err(|e| e.to_string())
}

/// The game session's name and process ids, if one is running.
fn running_game(state: &AppState) -> Option<(String, Vec<u32>)> {
    let opt = state.optimizer.lock().unwrap();
    let (id, name, _) = opt.active_game()?;
    let pids = opt.view(true).session.filter(|s| s.game_id == id).map(|s| s.pids).unwrap_or_default();
    Some((name, pids))
}

/// Per-app traffic from the bridge, busiest first.
#[tauri::command]
fn get_net_apps(state: S) -> bridge::NetView {
    let mut v = state.bridge.net();
    v.apps.sort_by(|a, b| (b.rx_bps + b.tx_bps).partial_cmp(&(a.rx_bps + a.tx_bps)).unwrap_or(std::cmp::Ordering::Equal).then(b.rx_total.cmp(&a.rx_total)));
    v
}

/// Generates Windows' own battery report (powercfg) and opens it in the default browser.
#[tauri::command]
async fn open_battery_report(state: S<'_>) -> R<()> {
    let dir = state.data_dir.clone();
    let path = tauri::async_runtime::spawn_blocking(move || battery::write_report(&dir))
        .await
        .map_err(|e| e.to_string())??;
    util::open_in_explorer(&path)
}

fn open_panel(app: &AppHandle) -> R<()> {
    if let Some(w) = app.get_webview_window("panel") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("index.html#/panel".into()))
        .title("PC Monitor — Telemetri")
        .inner_size(1280.0, 720.0)
        .min_inner_size(800.0, 480.0)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_telemetry_window(app: AppHandle) -> R<()> {
    open_panel(&app)
}

// ---------- sensor bridge + fans ----------

#[tauri::command]
fn bridge_status(state: S) -> bridge::BridgeState {
    let mut s = state.bridge.state();
    if s.status == "stopped" && state.bridge_exe.is_none() {
        s.status = "missing".into();
        s.message = Some("PcmBridge.exe bulunamadı (pnpm bridge ile derleyin)".into());
    }
    s
}

#[tauri::command]
fn bridge_start(state: S, elevated: bool) -> R<()> {
    let ec = state.settings.lock().unwrap().ec_fan_control;
    state.bridge.start(state.bridge_exe.clone(), elevated, ec)
}

#[tauri::command]
async fn bridge_stop(state: S<'_>) -> R<()> {
    state.bridge.stop();
    Ok(())
}

fn check_id(id: &str) -> R<()> {
    if id.is_empty() || id.chars().any(|c| c.is_whitespace()) {
        return Err("Geçersiz fan kimliği".into());
    }
    Ok(())
}

#[tauri::command]
fn fan_set(state: S, control_id: String, percent: f32) -> R<()> {
    check_id(&control_id)?;
    if !percent.is_finite() {
        return Err("Geçersiz fan değeri".into());
    }
    state.bridge.command(&format!("set {control_id} {}", percent.clamp(0.0, 100.0).round()))
}

#[tauri::command]
fn fan_auto(state: S, control_id: String) -> R<()> {
    check_id(&control_id)?;
    state.bridge.command(&format!("auto {control_id}"))
}

/// Turns off the EC's "full fan" boost mode (laptops).
#[tauri::command]
fn fan_boost_off(state: S) -> R<()> {
    state.bridge.command("boost off")
}

#[tauri::command]
fn get_fan_curves(state: S) -> Vec<FanCurve> {
    state.fan_curves.lock().unwrap().clone()
}

#[tauri::command]
fn save_fan_curve(state: S, curve: FanCurve) -> R<()> {
    check_id(&curve.control_id)?;
    if curve.points.len() < 2 {
        return Err("Eğri en az iki nokta içermeli".into());
    }
    {
        let mut curves = state.fan_curves.lock().unwrap();
        curves.retain(|c| c.control_id != curve.control_id);
        curves.push(curve);
    }
    state.save_curves()
}

#[tauri::command]
fn delete_fan_curve(state: S, control_id: String) -> R<()> {
    state.fan_curves.lock().unwrap().retain(|c| c.control_id != control_id);
    state.save_curves()
}

fn apply_fan_preset(app: &AppHandle, preset: &str) -> R<()> {
    if !automation::is_preset(preset) {
        return Err(format!("Bilinmeyen fan profili: {preset}"));
    }
    let state = app.state::<Arc<AppState>>();
    let snapshot = {
        let mut s = state.settings.lock().unwrap();
        s.fan_preset = preset.to_string();
        s.clone()
    };
    state.save_settings()?;
    // The telemetry loop picks the new preset up on its next tick.
    let _ = app.emit("settings", snapshot);
    Ok(())
}

#[tauri::command]
fn set_fan_preset(app: AppHandle, preset: String) -> R<()> {
    apply_fan_preset(&app, &preset)
}

#[tauri::command]
fn rgb_apply(app: AppHandle, state: S, config: RgbConfig) -> R<()> {
    check_rgb(&config)?;
    // Fixed modes are sent right away so a failure reaches the UI; the loop keeps them applied.
    if config.mode == "breathing" {
        if !state.bridge.is_running() {
            return Err("Sensör köprüsü çalışmıyor".into());
        }
        state.lighting.breathe([config.r, config.g, config.b], config.brightness, config.speed);
    } else if config.mode != "temperature" {
        state.lighting.send_now(&automation::rgb_command(&config, None), automation::rgb_shown(&config))?;
    } else if !state.bridge.is_running() {
        return Err("Sensör köprüsü çalışmıyor".into());
    }
    let snapshot = {
        let mut s = state.settings.lock().unwrap();
        s.rgb = Some(config);
        s.clone()
    };
    state.save_settings()?;
    let _ = app.emit("settings", snapshot);
    Ok(())
}

// ---------- settings ----------

#[tauri::command]
fn get_settings(state: S) -> Settings {
    state.settings.lock().unwrap().clone()
}

/// (Re)registers every global shortcut the app owns: benchmark toggle and OSD toggle.
fn register_hotkeys(app: &AppHandle, settings: &Settings) -> R<()> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for hotkey in [&settings.benchmark_hotkey, &settings.overlay.hotkey] {
        let hotkey = hotkey.trim();
        if hotkey.is_empty() || seen.iter().any(|s| s.eq_ignore_ascii_case(hotkey)) {
            continue;
        }
        seen.push(hotkey.to_string());
        if let Err(e) = gs.register(hotkey) {
            errors.push(format!("Kısayol atanamadı ({hotkey}): {e}"));
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

fn hotkey_matches(hotkey: &str, pressed: &Shortcut) -> bool {
    hotkey.trim().parse::<Shortcut>().map(|s| &s == pressed).unwrap_or(false)
}

/// Re-evaluates the OSD window off the calling thread (window creation must not run
/// inside a synchronous command handler).
fn refresh_overlay(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<Arc<AppState>>();
        let in_game = state.history.lock().unwrap().back().map(|s| s.game.is_some() || s.fps.is_some()).unwrap_or(false);
        overlay::sync(&app, &state, in_game, 1);
        overlay::place(&app, &state);
    });
}

fn toggle_overlay(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let snapshot = {
        let mut s = state.settings.lock().unwrap();
        s.overlay.enabled = !s.overlay.enabled;
        s.clone()
    };
    let _ = state.save_settings();
    let _ = app.emit("settings", snapshot);
    refresh_overlay(app);
}

#[tauri::command]
fn overlay_resize(app: AppHandle, state: S, width: f64, height: f64) {
    overlay::resize(&app, &state, width, height);
}

fn check_settings(settings: &Settings) -> R<()> {
    lightsched::validate(&settings.light_schedule)?;
    if colorramp::mode_scale(&settings.display_color_mode).is_none() {
        return Err("Geçersiz ekran renk modu".into());
    }
    keyhook::validate(&settings.keys)?;
    settings.panel_layout.validate()?;
    netrules::validate(&settings.net_rules)?;
    if !i18n::valid(&settings.language) {
        return Err("Geçersiz dil".into());
    }
    for look in settings.game_looks.values() {
        if look.fan_preset != "none" && !automation::is_preset(&look.fan_preset) {
            return Err(format!("Geçersiz fan profili: {}", look.fan_preset));
        }
        if let Some(rgb) = &look.rgb {
            check_rgb(rgb)?;
        }
    }
    if let Some(rgb) = &settings.rgb {
        check_rgb(rgb)?;
    }
    Ok(())
}

fn check_rgb(rgb: &RgbConfig) -> R<()> {
    if !["static", "rainbow", "temperature", "breathing", "off"].contains(&rgb.mode.as_str()) {
        return Err("Geçersiz aydınlatma modu".into());
    }
    if !(1..=fade::SPEED_MAX).contains(&rgb.speed) {
        return Err("Efekt hızı 1 ile 5 arasında olmalı".into());
    }
    if let Some(stops) = &rgb.temp_stops {
        automation::validate_temp_stops(stops)?;
    }
    Ok(())
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> R<()> {
    store_settings(&app, settings)
}

/// Checks, saves and applies a whole set of settings.
fn store_settings(app: &AppHandle, settings: Settings) -> R<()> {
    let state = app.state::<Arc<AppState>>();
    check_settings(&settings)?;
    let old = std::mem::replace(&mut *state.settings.lock().unwrap(), settings.clone());
    state.save_settings()?;
    // Other windows (OSD, telemetry panel) keep their own copy of the settings.
    let _ = app.emit("settings", settings.clone());
    if old.ec_fan_control != settings.ec_fan_control && state.bridge.is_running() {
        state.bridge.command(if settings.ec_fan_control { "ec on" } else { "ec off" })?;
    }
    if old.overlay != settings.overlay {
        refresh_overlay(app);
    }
    if old.language != settings.language {
        i18n::set(&settings.language);
        if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), tray_menu(app)) {
            let _ = tray.set_menu(Some(menu));
        }
    }
    if old.keys != settings.keys {
        keyhook::configure(&settings.keys);
    }

    if old.autostart != settings.autostart {
        let auto = app.autolaunch();
        let result = if settings.autostart { auto.enable() } else { auto.disable() };
        result.map_err(|e| format!("Otomatik başlatma ayarlanamadı: {e}"))?;
    }
    if old.benchmark_hotkey != settings.benchmark_hotkey || old.overlay.hotkey != settings.overlay.hotkey {
        if let Err(e) = register_hotkeys(app, &settings) {
            // Everything else stays saved; only the shortcut that could not be taken is rolled back.
            let snapshot = {
                let mut s = state.settings.lock().unwrap();
                s.benchmark_hotkey = old.benchmark_hotkey.clone();
                s.overlay.hotkey = old.overlay.hotkey.clone();
                s.clone()
            };
            let _ = state.save_settings();
            let _ = register_hotkeys(app, &snapshot);
            let _ = app.emit("settings", snapshot);
            return Err(e);
        }
    }
    Ok(())
}

// ---------- settings backup ----------

fn current_backup(state: &AppState) -> backup::Backup {
    let settings = state.settings.lock().unwrap().clone();
    let curves = state.fan_curves.lock().unwrap().clone();
    let games = state.games.lock().unwrap().clone();
    backup::Backup::new(settings, curves, &games, backup::Machine::of(&state.hardware), util::now_ms())
}

#[tauri::command]
fn save_backup(state: S, path: String) -> R<()> {
    current_backup(&state).write(std::path::Path::new(&path))
}

#[tauri::command]
fn read_backup(state: S, path: String) -> R<backup::Preview> {
    Ok(backup::Backup::read(std::path::Path::new(&path))?.preview(&backup::Machine::of(&state.hardware)))
}

#[derive(serde::Serialize)]
struct Restored {
    /// A backup of how things were before.
    undo: String,
    /// Something that could not be applied although the rest was.
    warning: Option<String>,
}

/// Takes the chosen parts from a backup.
#[tauri::command]
fn restore_backup(app: AppHandle, state: S, path: String, parts: Vec<backup::Section>) -> R<Restored> {
    let from = backup::Backup::read(std::path::Path::new(&path))?;
    let before = current_backup(&state);
    let settings = from.apply_to(&before.settings, &parts, &backup::Machine::of(&state.hardware));
    check_settings(&settings)?;
    if !automation::is_preset(&settings.fan_preset) || (settings.game_fan_preset != "none" && !automation::is_preset(&settings.game_fan_preset)) {
        return Err("Yedek dosyası bozuk".into());
    }
    // Alternates between two files, so undoing does not overwrite the backup it reads.
    let undo = |n: u8| state.data_dir.join(format!("before-restore-{n}.json"));
    let undo = if std::path::Path::new(&path) == undo(1) { undo(2) } else { undo(1) };
    before.write(&undo)?;
    if parts.contains(&backup::Section::Fans) {
        let old = std::mem::replace(&mut *state.fan_curves.lock().unwrap(), from.fan_curves.clone());
        state.save_curves()?;
        // A fan that loses its curve must not stay at the last speed that curve gave it.
        for c in old.iter().filter(|o| o.enabled && !from.fan_curves.iter().any(|n| n.enabled && n.control_id == o.control_id)) {
            let _ = state.bridge.command(&format!("auto {}", c.control_id));
        }
    }
    if parts.contains(&backup::Section::Games) {
        let mut games = state.games.lock().unwrap();
        for g in from.games {
            let here = g.exe.as_deref().is_some_and(|e| std::path::Path::new(e).is_file());
            if g.source == "manual" && here && !games.iter().any(|o| o.id == g.id) {
                games.push(games::Game { running: false, ..g });
            }
        }
        games::save_manual(&state.data_dir, &games)?;
        let _ = app.emit("games", games.clone());
    }
    // The values were checked above; what can still fail is taking a shortcut key.
    let warning = store_settings(&app, settings).err();
    Ok(Restored { undo: undo.to_string_lossy().into_owned(), warning })
}

// ---------- module A ----------

#[tauri::command]
fn list_games(state: S) -> Vec<games::Game> {
    state.games.lock().unwrap().clone()
}

#[tauri::command]
async fn scan_games(state: S<'_>) -> R<Vec<games::Game>> {
    let mut fresh = games::scan_all(&state.data_dir);
    let mut games = state.games.lock().unwrap();
    for g in fresh.iter_mut() {
        g.running = games.iter().any(|o| o.id == g.id && o.running);
    }
    *games = fresh.clone();
    Ok(fresh)
}

#[tauri::command]
fn add_manual_game(state: S, exe_path: String, name: Option<String>) -> R<games::Game> {
    let game = games::make_manual(&exe_path, name)?;
    let mut games = state.games.lock().unwrap();
    if games.iter().any(|g| g.id == game.id) {
        return Err("Bu oyun zaten listede".into());
    }
    games.push(game.clone());
    games::save_manual(&state.data_dir, &games)?;
    Ok(game)
}

#[tauri::command]
fn remove_game(state: S, id: String) -> R<()> {
    let mut games = state.games.lock().unwrap();
    games.retain(|g| g.id != id);
    games::save_manual(&state.data_dir, &games)
}

#[tauri::command]
fn optimizer_state(state: S) -> optimizer::OptimizerState {
    let enabled = state.settings.lock().unwrap().auto_optimize;
    state.optimizer.lock().unwrap().view(enabled)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ProcessInfo {
    pid: u32,
    name: String,
    exe: Option<String>,
    cpu: f32,
    mem_mb: f32,
    priority: Option<&'static str>,
    affinity: Option<String>,
}

#[tauri::command]
async fn list_processes(state: S<'_>) -> R<Vec<ProcessInfo>> {
    let procs = state.procs.lock().unwrap().clone();
    let mut out: Vec<ProcessInfo> = procs
        .into_iter()
        .filter(|p| p.pid != 0)
        .map(|p| ProcessInfo {
            priority: winproc::get_priority(p.pid).and_then(winproc::priority_name),
            affinity: winproc::get_affinity(p.pid).map(|a| format!("0x{:x}", a.0)),
            pid: p.pid,
            name: p.name,
            exe: p.exe.map(|e| e.to_string_lossy().to_string()),
            cpu: p.cpu,
            mem_mb: p.mem_mb,
        })
        .collect();
    out.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out)
}

#[tauri::command]
fn set_process_priority(pid: u32, priority: String) -> R<()> {
    let class = winproc::priority_from_name(&priority).ok_or("Geçersiz öncelik")?;
    winproc::set_priority(pid, class)
}

#[tauri::command]
fn set_process_affinity(pid: u32, mask: String) -> R<()> {
    winproc::set_affinity(pid, util::parse_mask(&mask)?)
}

#[tauri::command]
fn list_power_plans() -> Vec<winproc::PowerPlan> {
    winproc::list_power_plans()
}

#[tauri::command]
fn set_power_plan(guid: String) -> R<()> {
    winproc::set_power_plan(&guid)
}

// ---------- module B ----------

#[tauri::command]
async fn list_profiles(state: S<'_>, game_id: String) -> R<profiles::ProfileList> {
    Ok(profiles::list(&state.data_dir, &game_id))
}

#[tauri::command]
fn create_profile(state: S, game_id: String, name: String, description: String) -> R<profiles::Profile> {
    state.game(&game_id)?;
    profiles::create(&state.data_dir, &game_id, &name, &description)
}

#[tauri::command]
async fn delete_profile(state: S<'_>, game_id: String, profile_id: String) -> R<()> {
    profiles::delete(&state.data_dir, &game_id, &profile_id)
}

#[tauri::command]
async fn activate_profile(state: S<'_>, game_id: String, profile_id: Option<String>) -> R<profiles::ActivationReport> {
    let game = state.game(&game_id)?;
    profiles::activate(&state.data_dir, &game, profile_id.as_deref())
}

#[tauri::command]
fn open_profile_folder(state: S, game_id: String, profile_id: String) -> R<()> {
    profiles::open_folder(&state.data_dir, &game_id, &profile_id)
}

#[tauri::command]
async fn import_into_profile(
    state: S<'_>,
    game_id: String,
    profile_id: String,
    source_path: String,
    target_rel: String,
) -> R<u64> {
    let game = state.game(&game_id)?;
    profiles::import(&state.data_dir, &game, &profile_id, &source_path, &target_rel)
}

#[tauri::command]
async fn take_snapshot(state: S<'_>, game_id: String) -> R<u64> {
    profiles::take_snapshot(&state.data_dir, &state.game(&game_id)?)
}

#[tauri::command]
async fn capture_changes(state: S<'_>, game_id: String, profile_id: String) -> R<profiles::CaptureReport> {
    profiles::capture(&state.data_dir, &state.game(&game_id)?, &profile_id)
}

#[tauri::command]
fn get_config_paths(state: S, game_id: String) -> Vec<String> {
    profiles::get_config_paths(&state.data_dir, &game_id)
}

#[tauri::command]
async fn suggest_config_paths(state: S<'_>, game_id: String) -> R<Vec<String>> {
    Ok(profiles::suggest_config_paths(&state.data_dir, &state.game(&game_id)?))
}

#[tauri::command]
fn set_config_paths(state: S, game_id: String, paths: Vec<String>) -> R<()> {
    profiles::set_config_paths(&state.data_dir, &game_id, paths)
}

#[tauri::command]
async fn backup_configs(state: S<'_>, game_id: String, label: String) -> R<profiles::ConfigBackup> {
    profiles::backup_configs(&state.data_dir, &game_id, &label)
}

#[tauri::command]
fn list_config_backups(state: S, game_id: String) -> Vec<profiles::ConfigBackup> {
    profiles::list_config_backups(&state.data_dir, &game_id)
}

#[tauri::command]
async fn restore_config_backup(state: S<'_>, game_id: String, backup_id: String) -> R<u64> {
    profiles::restore_config_backup(&state.data_dir, &game_id, &backup_id)
}

#[tauri::command]
fn delete_config_backup(state: S, game_id: String, backup_id: String) -> R<()> {
    profiles::delete_config_backup(&state.data_dir, &game_id, &backup_id)
}

#[tauri::command]
async fn analyze_logs(state: S<'_>, game_id: String) -> R<Vec<logs::LogFinding>> {
    let game = state.game(&game_id)?;
    Ok(logs::analyze(std::path::Path::new(&game.install_dir)))
}

// ---------- module C ----------

fn begin_benchmark(app: &AppHandle, state: &AppState, seconds: u32, label: &str) -> R<()> {
    let mut b = state.benchmark.lock().unwrap();
    if b.is_some() {
        return Err("Zaten bir benchmark çalışıyor".into());
    }
    let run = benchmark::Run::new(seconds, label);
    let _ = app.emit("benchmark", run.state());
    *b = Some(run);
    Ok(())
}

fn end_benchmark(app: &AppHandle, state: &AppState) -> R<()> {
    let run = state.benchmark.lock().unwrap().take();
    if let Some(run) = run {
        let _ = app.emit("benchmark", benchmark::BenchState::default());
        let id = benchmark::finish(&state.data_dir, run)?;
        let _ = app.emit("benchmark-done", id);
    }
    Ok(())
}

fn toggle_benchmark(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let running = state.benchmark.lock().unwrap().is_some();
    let result = if running {
        end_benchmark(app, &state)
    } else {
        let seconds = state.settings.lock().unwrap().benchmark_seconds;
        begin_benchmark(app, &state, seconds, "Kısayol")
    };
    if let Err(e) = result {
        crate::errlog::error(format!("benchmark: {e}"));
    }
}

#[tauri::command]
fn start_benchmark(app: AppHandle, state: S, seconds: u32, label: String) -> R<()> {
    begin_benchmark(&app, &state, seconds, &label)
}

#[tauri::command]
fn stop_benchmark(app: AppHandle, state: S) -> R<()> {
    end_benchmark(&app, &state)
}

#[tauri::command]
fn benchmark_state(state: S) -> benchmark::BenchState {
    state.benchmark.lock().unwrap().as_ref().map(|r| r.state()).unwrap_or_default()
}

#[tauri::command]
async fn list_benchmarks(state: S<'_>) -> R<Vec<benchmark::Summary>> {
    Ok(benchmark::list(&state.data_dir))
}

#[tauri::command]
async fn get_benchmark(state: S<'_>, id: String) -> R<benchmark::BenchResult> {
    benchmark::get(&state.data_dir, &id)
}

#[tauri::command]
fn delete_benchmark(state: S, id: String) -> R<()> {
    benchmark::delete(&state.data_dir, &id)
}

#[tauri::command]
fn open_benchmark_folder(state: S) -> R<()> {
    let dir = benchmark::dir(&state.data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    util::open_in_explorer(&dir)
}

// ---------- app lifecycle ----------

fn find_bridge_exe(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("resources").join("bridge").join("PcmBridge.exe"));
        candidates.push(res.join("bridge").join("PcmBridge.exe"));
    }
    #[cfg(debug_assertions)]
    candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/resources/bridge/PcmBridge.exe")));
    candidates.into_iter().find(|p| p.is_file())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Undo everything the app changed on the system, then exit.
fn quit(app: &AppHandle) {
    shut_down(app);
    app.exit(0);
}

/// Gives everything back that the app holds: priorities, screen colours, keys, fans.
fn shut_down(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let procs = state.procs.lock().unwrap().clone();
    state.optimizer.lock().unwrap().shutdown(&procs, &state.data_dir);
    colorramp::reset();
    keyhook::set_block_win(false);
    state.bridge.stop();
}

/// The tray's menu, in the current UI language.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    use i18n::tr;
    let show = MenuItem::with_id(app, "show", tr("PC Monitor'ü göster"), true, None::<&str>)?;
    let panel = MenuItem::with_id(app, "panel", tr("Telemetri paneli"), true, None::<&str>)?;
    let bench = MenuItem::with_id(app, "bench", tr("Benchmark başlat / durdur"), true, None::<&str>)?;
    let osd = MenuItem::with_id(app, "osd", tr("Oyun içi göstergeyi aç / kapat"), true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "quit", tr("Çıkış"), true, None::<&str>)?;
    let mut preset_items = Vec::new();
    for (id, label) in automation::PRESETS {
        preset_items.push(MenuItem::with_id(app, format!("fan:{id}"), tr(label), true, None::<&str>)?);
    }
    let preset_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
        preset_items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>).collect();
    let fans = Submenu::with_items(app, tr("Fan profili"), true, &preset_refs)?;
    Menu::with_items(app, &[&show, &panel, &osd, &fans, &bench, &exit])
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("PC Monitor")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "panel" => {
                let _ = open_panel(app);
            }
            "bench" => toggle_benchmark(app),
            "osd" => toggle_overlay(app),
            "quit" => quit(app),
            id => {
                if let Some(preset) = id.strip_prefix("fan:") {
                    if let Err(e) = apply_fan_preset(app, preset) {
                        crate::errlog::error(&e);
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let osd = app.state::<Arc<AppState>>().settings.lock().unwrap().overlay.hotkey.clone();
                        if hotkey_matches(&osd, shortcut) {
                            toggle_overlay(app);
                        } else {
                            toggle_benchmark(app);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            errlog::init(&data_dir);
            update::settle(&data_dir);
            optimizer::recover(&data_dir);

            let mut hw = hardware::detect();
            if gpu::nvml_available() {
                if let Some(g) = hw.gpus.iter_mut().find(|g| g.vendor == "nvidia") {
                    g.nvml = true;
                }
            }
            let settings_path = data_dir.join("settings.json");
            let load_problems: Vec<util::LoadProblem> = [
                util::repair_json::<Settings>(&settings_path),
                util::repair_json::<Vec<state::FanCurve>>(&data_dir.join("fan_curves.json")),
                util::repair_json::<Vec<games::Game>>(&games::manual_path(&data_dir)),
            ]
            .into_iter()
            .flatten()
            .collect();
            let settings: Settings = util::load_json(&settings_path).unwrap_or_else(|| Settings::for_hardware(&hw));
            keyhook::configure(&settings.keys);
            i18n::set(&settings.language);

            let bridge = bridge::Bridge::new();
            let state = Arc::new(AppState {
                lighting: fade::Lighting::new(bridge.clone()),
                bridge_exe: find_bridge_exe(&handle),
                games: Mutex::new(games::scan_all(&data_dir)),
                fan_curves: Mutex::new(AppState::load_curves(&data_dir)),
                cooling: Mutex::new(cooling::Cooling::load(&data_dir)),
                new_apps: Mutex::new(newapps::NewApps::load(&data_dir)),
                conflicts: Default::default(),
                hardware: hw,
                data_dir,
                settings: Mutex::new(settings.clone()),
                history: Mutex::new(VecDeque::new()),
                bridge,
                optimizer: Mutex::new(optimizer::Optimizer::default()),
                benchmark: Mutex::new(None),
                procs: Mutex::new(Vec::new()),
                overlay_size: Mutex::new((320.0, 200.0)),
                load_problems: Mutex::new(load_problems),
            });
            let _ = state.save_settings();
            app.manage(state.clone());

            build_tray(&handle)?;
            // Launched by Windows at sign-in: stay in the tray.
            if !std::env::args().any(|a| a == "--minimized") {
                show_main(&handle);
            }
            if let Err(e) = register_hotkeys(&handle, &settings) {
                crate::errlog::error(&e);
            }
            if settings.start_bridge_on_launch {
                let _ = state.bridge.start(state.bridge_exe.clone(), settings.bridge_elevated, settings.ec_fan_control);
            }
            telemetry::spawn(handle, state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let app = window.app_handle();
                let to_tray = app.state::<Arc<AppState>>().settings.lock().unwrap().minimize_to_tray;
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    quit(app);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            check_update,
            install_update,
            take_update_outcome,
            get_rivals,
            dismiss_rival,
            save_backup,
            read_backup,
            restore_backup,
            log_ui_error,
            open_log_folder,
            list_sessions,
            get_session,
            delete_session,
            get_cooling,
            restart_cooling,
            get_new_apps,
            dismiss_new_apps,
            get_osd_blocked,
            dismiss_osd_blocked,
            get_load_problems,
            dismiss_load_problems,
            open_release_page,
            open_sensor_log_folder,
            export_telemetry,
            get_hardware,
            get_history,
            get_batteries,
            get_disk_health,
            get_network,
            get_net_apps,
            get_firmware,
            open_vendor_page,
            get_color_mode,
            open_battery_report,
            open_telemetry_window,
            bridge_status,
            bridge_start,
            bridge_stop,
            set_fan_preset,
            fan_boost_off,
            rgb_apply,
            overlay_resize,
            fan_set,
            fan_auto,
            get_fan_curves,
            save_fan_curve,
            delete_fan_curve,
            get_settings,
            save_settings,
            list_games,
            scan_games,
            add_manual_game,
            remove_game,
            optimizer_state,
            list_processes,
            set_process_priority,
            set_process_affinity,
            list_power_plans,
            set_power_plan,
            list_profiles,
            create_profile,
            delete_profile,
            activate_profile,
            open_profile_folder,
            import_into_profile,
            take_snapshot,
            capture_changes,
            get_config_paths,
            suggest_config_paths,
            set_config_paths,
            backup_configs,
            list_config_backups,
            restore_config_backup,
            delete_config_backup,
            analyze_logs,
            start_benchmark,
            stop_benchmark,
            benchmark_state,
            list_benchmarks,
            get_benchmark,
            delete_benchmark,
            open_benchmark_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PC Monitor");
}
