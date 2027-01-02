mod approval;
mod automation;
mod battery;
mod disks;
mod drivers;
mod errlog;
mod backup;
mod benchmark;
mod bridge;
mod brightness;
mod cooling;
mod ddc;
mod colorramp;
mod excel;
mod fade;
mod games;
mod gpu;
mod guard;
mod hardware;
mod health;
mod i18n;
mod keyhook;
mod lightsched;
mod fantest;
mod loadlog;
mod nightfan;
mod logs;
mod net;
mod netrules;
mod newapps;
mod optimizer;
mod overlay;
mod playfps;
mod powersource;
mod quickprofile;
mod profiles;
mod rivals;
mod sensorlog;
mod sessions;
mod shortcuts;
mod state;
mod telemetry;
mod toasts;
mod turbo;
mod update;
mod util;
mod whea;
mod window;
mod winproc;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_automation;

use state::{AppState, FanCurve, RgbConfig, Settings};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri_plugin_autostart::ManagerExt;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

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

// ---------- load history and Excel files ----------

/// Runs disk work away from the window's thread.
async fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())
}

/// Times are unix seconds.
#[tauri::command]
async fn get_load_history(state: S<'_>, from: u64, to: u64, bucket_s: u64) -> R<loadlog::History> {
    let dir = state.data_dir.clone();
    in_background(move || loadlog::history(&dir, from, to, bucket_s)).await
}

/// The programs that used the most, busiest first.
#[tauri::command]
async fn get_load_programs(state: S<'_>, from: u64, to: u64) -> R<Vec<loadlog::ProgramUse>> {
    let dir = state.data_dir.clone();
    in_background(move || {
        let (_, mut list) = loadlog::programs(&dir, from, to);
        list.truncate(30);
        list
    })
    .await
}

#[tauri::command]
async fn clear_load_history(state: S<'_>) -> R<()> {
    let dir = state.data_dir.clone();
    in_background(move || loadlog::clear(&dir)).await?
}

#[tauri::command]
async fn export_loads(state: S<'_>, path: std::path::PathBuf, from: u64, to: u64) -> R<()> {
    let dir = state.data_dir.clone();
    let hw = &state.hardware;
    let machine = excel::Machine { cpu: hw.cpu.brand.clone(), gpu: hw.gpus.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", "), memory_mb: hw.memory_total_mb as f32 };
    in_background(move || excel::write(&path, &excel::loads(&dir, from, to, &machine), sensorlog::local_offset_ms())).await?
}

#[tauri::command]
async fn export_processes(state: S<'_>, path: std::path::PathBuf) -> R<()> {
    let list: Vec<excel::Process> = process_list(&state)
        .into_iter()
        .map(|p| excel::Process {
            cores: p.affinity.as_deref().and_then(|a| util::parse_mask(a).ok()).map(|m| m.count_ones()),
            pid: p.pid,
            name: p.name,
            exe: p.exe,
            cpu: p.cpu,
            mem_mb: p.mem_mb,
            priority: p.priority,
        })
        .collect();
    in_background(move || excel::write(&path, &excel::processes(&list), 0)).await?
}

/// The play history of one game, or of all of them.
#[tauri::command]
async fn export_sessions(state: S<'_>, path: std::path::PathBuf, game_id: Option<String>) -> R<()> {
    let dir = state.data_dir.clone();
    in_background(move || {
        let mut list = sessions::all(&dir);
        list.retain(|s| game_id.as_ref().is_none_or(|g| *g == s.summary.game_id));
        excel::write(&path, &excel::sessions(&list), sensorlog::local_offset_ms())
    })
    .await?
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
fn get_update(updates: State<update::Updates>) -> update::View {
    updates.0.lock().unwrap().view.clone()
}

#[tauri::command]
fn check_update(app: AppHandle) {
    look_for_update(&app);
}

#[tauri::command]
fn dismiss_update(app: AppHandle) {
    change_update(&app, |w| w.view.dismissed = true);
}

/// Changes what is known about updates and tells the window.
fn change_update<T>(app: &AppHandle, f: impl FnOnce(&mut update::Watch) -> T) -> T {
    let (done, view) = {
        let updates = app.state::<update::Updates>();
        let mut watch = updates.0.lock().unwrap();
        (f(&mut watch), watch.view.clone())
    };
    let _ = app.emit("update", view);
    done
}

/// Asks GitHub in the background.
pub(crate) fn look_for_update(app: &AppHandle) {
    if !change_update(app, |w| w.begin()) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let found = update::check();
        change_update(&app, |w| w.done(found));
    });
}

/// Downloads the newest release, checks it, hands over to its installer and closes the app;
/// the new version starts by itself.
#[tauri::command]
async fn install_update(app: AppHandle) -> R<()> {
    if change_update(&app, |w| w.view.installing.replace(0)).is_some() {
        return Ok(());
    }
    let handle = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Arc<AppState>>().inner().clone();
        let busy = || state.optimizer.lock().unwrap().active_game().map(|(_, name, _)| format!("{name} açıkken güncelleme kurulmaz; önce oyunu kapatın"));
        if let Some(e) = busy() {
            return Err(e);
        }
        let ready = update::download(&state.data_dir, &|p| {
            change_update(&app, |w| w.view.installing = Some(p));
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
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    if done.is_err() {
        change_update(&handle, |w| w.view.installing = None);
    }
    done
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

// ---------- cooling guard ----------

#[tauri::command]
fn get_guard(state: S) -> guard::GuardView {
    state.guard.lock().unwrap().view()
}

/// Closes the warning about a stopped fan; it comes back if the fan turns and stops again.
#[tauri::command]
fn close_fan_warning(state: S, id: String) {
    state.guard.lock().unwrap().close(&id);
}

#[tauri::command]
fn cancel_heat_shutdown(state: S) -> R<()> {
    if state.guard.lock().unwrap().view().shutting_down {
        guard::cancel_shutdown()?;
        state.guard.lock().unwrap().decline_shutdown();
    }
    Ok(())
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

/// Memory speed, Resizable BAR, PCIe links, Secure Boot, TPM and hardware errors.
#[tauri::command]
async fn get_health(state: S<'_>) -> R<health::Health> {
    let gpus = state.hardware.gpus.clone();
    tauri::async_runtime::spawn_blocking(move || health::read(&gpus, util::now_ms())).await.map_err(|e| e.to_string())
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
        s.message = Some(bridge::MISSING.into());
    }
    s
}

/// The same without the sensors, for what every page shows.
#[tauri::command]
fn bridge_summary(state: S) -> bridge::BridgeSummary {
    let mut s = state.bridge.summary();
    if s.status == "stopped" && state.bridge_exe.is_none() {
        s.status = "missing".into();
        s.message = Some(bridge::MISSING.into());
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

/// Whether Windows asks each time the bridge starts, or was told once that it may.
#[tauri::command]
async fn get_bridge_approval(state: S<'_>) -> R<approval::Approval> {
    let exe = state.bridge_exe.clone();
    tauri::async_runtime::spawn_blocking(move || exe.as_deref().and_then(|e| e.parent()).map_or(approval::Approval::Unavailable, approval::state))
        .await
        .map_err(|e| e.to_string())
}

/// Windows asks here, once.
#[tauri::command]
async fn set_bridge_approval(state: S<'_>, on: bool) -> R<approval::Approval> {
    let dir = state.bridge_exe.as_deref().and_then(|e| e.parent()).ok_or(bridge::MISSING)?.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || approval::set(on, &dir).map(|_| approval::state(&dir)))
        .await
        .map_err(|e| e.to_string())?
}

fn check_id(id: &str) -> R<()> {
    if id.is_empty() || id.chars().any(|c| c.is_whitespace()) {
        return Err("Geçersiz fan kimliği".into());
    }
    Ok(())
}

fn not_being_tried(state: &AppState, id: &str) -> R<()> {
    if state.fan_test.lock().unwrap().busy() == Some(id) {
        return Err("Bu fan şu an deneniyor".into());
    }
    Ok(())
}

#[tauri::command]
fn start_fan_test(state: S, control_id: String, kind: fantest::Kind) -> R<()> {
    turbo::check_off(&state)?;
    fantest::start(&state, &control_id, kind)
}

/// Ends the running test, or closes the result of the last one.
#[tauri::command]
fn stop_fan_test(state: S) {
    state.fan_test.lock().unwrap().stop();
}

#[tauri::command]
fn get_fan_test(state: S) -> fantest::View {
    state.fan_test.lock().unwrap().view()
}

#[tauri::command]
fn fan_set(state: S, control_id: String, percent: f32) -> R<()> {
    check_id(&control_id)?;
    if !percent.is_finite() {
        return Err("Geçersiz fan değeri".into());
    }
    turbo::check_off(&state)?;
    not_being_tried(&state, &control_id)?;
    state.bridge.command(&format!("set {control_id} {}", percent.clamp(0.0, 100.0).round()))
}

#[tauri::command]
fn fan_auto(state: S, control_id: String) -> R<()> {
    check_id(&control_id)?;
    turbo::check_off(&state)?;
    not_being_tried(&state, &control_id)?;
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

/// The power plan in use and the ones this computer has.
fn power_plans() -> (Option<String>, Vec<String>) {
    let plans = winproc::list_power_plans();
    (plans.iter().find(|p| p.active).map(|p| p.guid.clone()), plans.into_iter().map(|p| p.guid).collect())
}

/// Which one-click profile holds, and what of it waits for the running game to end.
pub(crate) fn quick_profile_view(state: &AppState) -> quickprofile::View {
    let (in_use, available) = power_plans();
    let game = state.history.lock().unwrap().back().and_then(|s| s.game.as_ref().map(|g| g.id.clone()));
    let usual = state.optimizer.lock().unwrap().usual_power_plan(in_use);
    let settings = state.settings.lock().unwrap().clone();
    quickprofile::view(&settings, game.as_deref(), usual.as_deref(), &available, &state.brightness.levels())
}

#[tauri::command]
fn get_quick_profile(state: S) -> quickprofile::View {
    quick_profile_view(&state)
}

#[tauri::command]
fn choose_quick_profile(app: AppHandle, id: String) -> R<()> {
    use_quick_profile(&app, &id)
}

fn use_quick_profile(app: &AppHandle, id: &str) -> R<()> {
    let state = app.state::<Arc<AppState>>();
    let done = quickprofile::choose(&state, id, &power_plans().1, winproc::set_power_plan);
    // Even when the power plan could not be set, the fans and the lights did change.
    settings_changed(app);
    done
}

/// Shows the windows and the tray menu what the backend changed in the settings.
fn settings_changed(app: &AppHandle) {
    let snapshot = app.state::<Arc<AppState>>().settings.lock().unwrap().clone();
    let _ = app.emit("settings", snapshot);
    sync_tray(app, true);
}

/// What is known of the monitors; "brightness" events tell what changes.
#[tauri::command]
fn get_brightness(state: S) -> brightness::View {
    state.brightness.view()
}

#[tauri::command]
fn reread_brightness(state: S) {
    state.brightness.reread();
}

#[tauri::command]
fn set_brightness(state: S, key: String, percent: u8) -> R<()> {
    if percent > 100 {
        return Err(format!("Geçersiz parlaklık: %{percent}"));
    }
    state.brightness.wish(&[(key, percent)].into());
    Ok(())
}

/// The thread that talks to the monitors.
fn start_brightness(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<Arc<AppState>>();
        // The tray menu offers the monitors that answer.
        state.brightness.reread();
        state.brightness.run(ddc::monitors, |view| {
            let _ = app.emit("brightness", view);
            sync_tray(&app, false);
            if view.failed.is_empty() {
                return;
            }
            errlog::error(brightness::failed_message(&view.failed, false));
            // An open window says so itself.
            let open = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
            if !open {
                tell(&app, Ok(Some(brightness::failed_message(&view.failed, i18n::en()))));
            }
        });
    });
}

/// Seconds of turbo cooling to go; null = off.
#[tauri::command]
fn get_turbo(state: S) -> Option<u32> {
    state.turbo.lock().unwrap().left()
}

#[tauri::command]
fn toggle_turbo(app: AppHandle) -> R<bool> {
    switch_turbo(&app)
}

fn switch_turbo(app: &AppHandle) -> R<bool> {
    let state = app.state::<Arc<AppState>>();
    let on = turbo::toggle(&state);
    let left = state.turbo.lock().unwrap().left();
    let _ = app.emit("turbo", left);
    sync_tray(app, true);
    on
}

#[tauri::command]
fn toggle_lights(app: AppHandle) -> R<bool> {
    switch_lights(&app)
}

fn switch_lights(app: &AppHandle) -> R<bool> {
    let off = shortcuts::toggle_lights(&app.state::<Arc<AppState>>());
    settings_changed(app);
    off
}

/// A shortcut or a click in the tray menu. The window may be closed, so a notification says
/// what happened, unless it is plain to see (the lights, the overlay).
fn run_action(app: &AppHandle, action: shortcuts::Action) {
    use shortcuts::Action;
    let said = match action {
        Action::Overlay => return toggle_overlay(app),
        Action::Benchmark => return toggle_benchmark(app),
        Action::NextProfile => {
            let chosen = app.state::<Arc<AppState>>().settings.lock().unwrap().quick_profiles.chosen.clone();
            return run_profile(app, shortcuts::next_profile(&chosen));
        }
        Action::Turbo => switch_turbo(app).map(|on| Some(shortcuts::turbo_message(on, i18n::en()).to_string())),
        Action::Lights => switch_lights(app).map(|_| None),
    };
    tell(app, said);
}

const IN_TRAY: &str = "PC Monitor arka planda çalışmaya devam ediyor. Simgesi saatin yanında; tamamen kapatmak için sağ tıklayıp Çıkış'ı seçin.";

/// The first closed window looks like the end of the app; says that it is not.
fn explain_tray(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    if !state.settings.lock().unwrap().first_time_in_tray() {
        return;
    }
    let _ = state.save_settings();
    settings_changed(app);
    tell(app, Ok(Some(i18n::tr(IN_TRAY).to_string())));
}

fn run_profile(app: &AppHandle, id: &str) {
    let done = use_quick_profile(app, id);
    let waits = !quick_profile_view(&app.state::<Arc<AppState>>()).waiting.is_empty();
    tell(app, done.map(|_| Some(shortcuts::profile_message(id, waits, i18n::en()))));
}

pub(crate) fn tell(app: &AppHandle, said: R<Option<String>>) {
    use tauri_plugin_notification::NotificationExt;
    let body = match said {
        Ok(None) => return,
        Ok(Some(text)) => text,
        Err(e) => {
            errlog::error(&e);
            i18n::tr(&e).to_string()
        }
    };
    let _ = app.notification().builder().title("PC Monitor").body(body).show();
}

#[tauri::command]
fn edit_quick_profile(app: AppHandle, state: S, id: String, profile: quickprofile::Profile) -> R<()> {
    if let Some(rgb) = &profile.rgb {
        check_rgb(rgb)?;
    }
    let (in_use, available) = power_plans();
    let done = quickprofile::edit(&state, &id, profile, in_use, &available, winproc::set_power_plan);
    settings_changed(&app);
    done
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
        s.lights_off = false;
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

/// (Re)registers every global shortcut the app owns.
fn register_hotkeys(app: &AppHandle, settings: &Settings) -> R<()> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (_, hotkey) in shortcuts::all(settings) {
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
    guard::validate(&settings.guard)?;
    nightfan::validate(&settings.fan_night)?;
    fantest::validate(&settings.fan_info)?;
    quickprofile::validate(&settings.quick_profiles)?;
    shortcuts::validate(settings)?;
    for rgb in quickprofile::IDS.iter().filter_map(|id| settings.quick_profiles.get(id)?.rgb.as_ref()) {
        check_rgb(rgb)?;
    }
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
    if shortcuts::all(&old) != shortcuts::all(&settings) {
        if let Err(e) = register_hotkeys(app, &settings) {
            // Everything else stays saved; only the shortcut that could not be taken is rolled back.
            let snapshot = {
                let mut s = state.settings.lock().unwrap();
                s.benchmark_hotkey = old.benchmark_hotkey.clone();
                s.overlay.hotkey = old.overlay.hotkey.clone();
                s.shortcuts = old.shortcuts.clone();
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

fn process_list(state: &AppState) -> Vec<ProcessInfo> {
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
    out
}

#[tauri::command]
async fn list_processes(state: S<'_>) -> R<Vec<ProcessInfo>> {
    Ok(process_list(&state))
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

/// The entries of the tray menu that show a state, and what they showed last.
struct TrayItems {
    checks: Vec<CheckMenuItem<tauri::Wry>>,
    shown: Vec<bool>,
    /// The monitors, each with its steps of brightness.
    monitors: Vec<(Submenu<tauri::Wry>, Vec<CheckMenuItem<tauri::Wry>>)>,
    groups: Vec<brightness::Group>,
}

#[derive(Default)]
struct Tray(Mutex<Option<TrayItems>>);

/// Whether each of the entries with a mark is on: the quick profiles, turbo cooling, lights off.
fn tray_states(state: &AppState) -> Vec<bool> {
    let active = quick_profile_view(state).active;
    let turbo = state.turbo.lock().unwrap().left().is_some();
    let lights_off = state.settings.lock().unwrap().lights_off;
    quickprofile::IDS.iter().map(|id| active.as_deref() == Some(*id)).chain([turbo, lights_off]).collect()
}

fn tray_monitors(state: &AppState) -> Vec<brightness::Group> {
    brightness::groups(&state.brightness.view().screens, i18n::en())
}

/// Puts the check marks and the brightness right. Windows flips the mark of an entry that is
/// clicked, whatever comes of the click, so after one (`always`) they are set even when
/// nothing changed.
pub(crate) fn sync_tray(app: &AppHandle, always: bool) {
    let state = app.state::<Arc<AppState>>();
    let (states, groups) = (tray_states(&state), tray_monitors(&state));
    let handle = app.clone();
    // Several threads come here; the menu belongs to the main one, where they take turns.
    let _ = app.run_on_main_thread(move || show_in_tray(&handle, states, groups, always));
}

fn show_in_tray(app: &AppHandle, states: Vec<bool>, groups: Vec<brightness::Group>, always: bool) {
    let tray = app.state::<Tray>();
    let mut tray = tray.0.lock().unwrap();
    let Some(items) = tray.as_mut() else { return };
    let keys = |g: &[brightness::Group]| g.iter().map(|g| g.key.clone()).collect::<Vec<_>>();
    if keys(&items.groups) != keys(&groups) {
        drop(tray);
        // A monitor came or went. An open menu must not be taken away; the next call does it.
        if !winproc::menu_open() {
            if let (Some(icon), Ok(menu)) = (app.tray_by_id("main"), tray_menu(app)) {
                let _ = icon.set_menu(Some(menu));
            }
        }
        return;
    }
    if always || items.shown != states {
        for (item, on) in items.checks.iter().zip(&states) {
            let _ = item.set_checked(*on);
        }
        items.shown = states;
    }
    if always || items.groups != groups {
        for ((menu, steps), group) in items.monitors.iter().zip(&groups) {
            let _ = menu.set_text(&group.label);
            for (item, step) in steps.iter().zip(brightness::STEPS) {
                let _ = item.set_checked(group.is_at(step));
            }
        }
        items.groups = groups;
    }
}

/// The tray's menu, in the current UI language.
fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    use i18n::tr;
    type Item<'a> = &'a dyn tauri::menu::IsMenuItem<tauri::Wry>;
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, tr(label), true, None::<&str>);
    let presets = automation::PRESETS.iter().map(|(id, label)| item(&format!("fan:{id}"), label)).collect::<Result<Vec<_>, _>>()?;
    let fans = Submenu::with_items(app, tr("Fan profili"), true, &presets.iter().map(|i| i as Item).collect::<Vec<_>>())?;

    let states = tray_states(&app.state::<Arc<AppState>>());
    let entries = [
        ("profile:silent", "Sessiz"),
        ("profile:balanced", "Dengeli"),
        ("profile:performance", "Performans"),
        ("turbo", "Turbo soğutma (2 dakika)"),
        ("lights", "Işıkları kapat"),
    ];
    let checks = entries.iter().zip(&states).map(|((id, label), on)| CheckMenuItem::with_id(app, *id, tr(label), true, *on, None::<&str>)).collect::<Result<Vec<_>, _>>()?;
    let quick = Submenu::with_items(app, tr("Hızlı profil"), true, &checks[..3].iter().map(|i| i as Item).collect::<Vec<_>>())?;

    let groups = tray_monitors(&app.state::<Arc<AppState>>());
    let mut monitors = Vec::new();
    for g in &groups {
        let steps = brightness::STEPS
            .iter()
            .map(|step| {
                let label = if i18n::en() { format!("{step}%") } else { format!("%{step}") };
                CheckMenuItem::with_id(app, brightness::step_id(g, *step), label, true, g.is_at(*step), None::<&str>)
            })
            .collect::<Result<Vec<_>, _>>()?;
        monitors.push((Submenu::with_items(app, &g.label, true, &steps.iter().map(|i| i as Item).collect::<Vec<_>>())?, steps));
    }
    // A single monitor needs no list of its own.
    let brightness = match &monitors[..] {
        [] => None,
        [(one, _)] => Some(one.clone()),
        all => Some(Submenu::with_items(app, tr("Monitör parlaklığı"), true, &all.iter().map(|(m, _)| m as Item).collect::<Vec<_>>())?),
    };

    let menu = Menu::with_items(
        app,
        &[
            &item("show", "PC Monitor'ü göster")?,
            &item("panel", "Telemetri paneli")?,
            &item("osd", "Oyun içi göstergeyi aç / kapat")?,
            &PredefinedMenuItem::separator(app)?,
            &quick,
            &fans,
            &checks[3],
            &checks[4],
            &PredefinedMenuItem::separator(app)?,
            &item("bench", "Benchmark başlat / durdur")?,
            &item("quit", "Çıkış")?,
        ],
    )?;
    if let Some(brightness) = &brightness {
        // Right after the lights.
        menu.insert(brightness, 8)?;
    }
    *app.state::<Tray>().0.lock().unwrap() = Some(TrayItems { checks, shown: states, monitors, groups });
    Ok(menu)
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = tray_menu(app)?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("PC Monitor")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => window::show(app),
            "panel" => {
                let _ = open_panel(app);
            }
            "bench" => toggle_benchmark(app),
            "osd" => toggle_overlay(app),
            "turbo" => run_action(app, shortcuts::Action::Turbo),
            "lights" => run_action(app, shortcuts::Action::Lights),
            "quit" => quit(app),
            id => {
                if let Some(profile) = id.strip_prefix("profile:") {
                    run_profile(app, profile);
                } else if let Some(levels) = brightness::step_wish(id, &app.state::<Arc<AppState>>().brightness.view().screens) {
                    app.state::<Arc<AppState>>().brightness.wish(&levels);
                    sync_tray(app, true);
                } else if let Some(preset) = id.strip_prefix("fan:") {
                    if let Err(e) = apply_fan_preset(app, preset) {
                        crate::errlog::error(&e);
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            match event {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => window::show(tray.app_handle()),
                // The menu may be next; by then the brightness set with the monitor's own buttons is known.
                TrayIconEvent::Enter { .. } => tray.app_handle().state::<Arc<AppState>>().brightness.reread(),
                _ => {}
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
    // Started as administrator for one small job of the sensor bridge: no window, no app.
    if let Some(code) = approval::handle_args() {
        std::process::exit(code);
    }
    tauri::Builder::default()
        // Any program can trigger this (window::hear_other_copies): never use what it sends.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| window::show(app)))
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
                        let action = shortcuts::action_for(&app.state::<Arc<AppState>>().settings.lock().unwrap(), shortcut);
                        if let Some(action) = action {
                            run_action(app, action);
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
            if !window::hear_other_copies(&app.config().identifier) {
                errlog::error("pencere: yönetici olmayan ikinci açılış pencereyi öne getiremeyecek");
            }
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
                whea: Mutex::new(whea::Watch::load(&data_dir)),
                new_apps: Mutex::new(newapps::NewApps::load(&data_dir)),
                conflicts: Default::default(),
                guard: Default::default(),
                fan_test: Default::default(),
                turbo: Default::default(),
                brightness: Default::default(),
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

            app.manage(Tray::default());
            app.manage(window::Main::default());
            app.manage(update::Updates::default());
            build_tray(&handle)?;
            start_brightness(&handle);
            // Launched by Windows at sign-in: stay in the tray.
            if !std::env::args().any(|a| a == "--minimized") {
                window::show(&handle);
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
                    window::hide(window);
                    explain_tray(app);
                } else {
                    quit(app);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_update,
            check_update,
            dismiss_update,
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
            get_health,
            get_cooling,
            restart_cooling,
            get_new_apps,
            dismiss_new_apps,
            get_osd_blocked,
            dismiss_osd_blocked,
            get_guard,
            start_fan_test,
            stop_fan_test,
            get_fan_test,
            close_fan_warning,
            cancel_heat_shutdown,
            get_load_problems,
            dismiss_load_problems,
            open_release_page,
            open_sensor_log_folder,
            export_telemetry,
            get_load_history,
            get_load_programs,
            clear_load_history,
            export_loads,
            export_processes,
            export_sessions,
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
            bridge_summary,
            get_bridge_approval,
            set_bridge_approval,
            bridge_start,
            bridge_stop,
            set_fan_preset,
            fan_boost_off,
            rgb_apply,
            get_quick_profile,
            choose_quick_profile,
            edit_quick_profile,
            get_brightness,
            reread_brightness,
            set_brightness,
            get_turbo,
            toggle_turbo,
            toggle_lights,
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
        .build(tauri::generate_context!())
        .expect("error while running PC Monitor")
        .run(|app, event| match event {
            // Without a window the app lives on in the tray; quitting comes with a code.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } if label == window::LABEL => window::gone(app),
            _ => {}
        });
}
