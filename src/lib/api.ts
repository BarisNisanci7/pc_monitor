import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type * as T from "./types";
import { tb } from "./i18n";

// Tauri converts camelCase argument keys to the snake_case Rust parameter names.

export const api = {
  // sensor log
  openSensorLogFolder: () => invoke<void>("open_sensor_log_folder"),
  /** Writes the last 5 minutes to a CSV; returns its path. */
  exportTelemetry: () => invoke<string>("export_telemetry"),
  getLoadHistory: (from: number, to: number, bucketS: number) => invoke<T.LoadHistory>("get_load_history", { from, to, bucketS }),
  getLoadPrograms: (from: number, to: number) => invoke<T.ProgramUse[]>("get_load_programs", { from, to }),
  clearLoadHistory: () => invoke<void>("clear_load_history"),
  exportLoads: (path: string, from: number, to: number) => invoke<void>("export_loads", { path, from, to }),
  exportProcesses: (path: string) => invoke<void>("export_processes", { path }),
  exportSessions: (path: string, gameId: string | null) => invoke<void>("export_sessions", { path, gameId }),

  // update check (GitHub releases; read-only)
  logUiError: (message: string) => invoke<void>("log_ui_error", { message }),
  openLogFolder: () => invoke<void>("open_log_folder"),
  listSessions: () => invoke<T.GameSessionSummary[]>("list_sessions"),
  getSession: (id: string) => invoke<T.GameSession>("get_session", { id }),
  deleteSession: (id: string) => invoke<void>("delete_session", { id }),
  getCooling: () => invoke<T.CoolingHealth[]>("get_cooling"),
  restartCooling: (part: T.CoolingHealth["part"]) => invoke<void>("restart_cooling", { part }),
  getNewApps: () => invoke<T.NewAppsView>("get_new_apps"),
  dismissNewApps: (name: string | null) => invoke<void>("dismiss_new_apps", { name }),
  getOsdBlocked: () => invoke<string | null>("get_osd_blocked"),
  dismissOsdBlocked: () => invoke<void>("dismiss_osd_blocked"),
  getLoadProblems: () => invoke<T.LoadProblem[]>("get_load_problems"),
  dismissLoadProblems: () => invoke<void>("dismiss_load_problems"),
  getUpdate: () => invoke<T.UpdateState>("get_update"),
  /** Asks GitHub in the background; the answer comes as an "update" event. */
  checkUpdate: () => invoke<void>("check_update"),
  dismissUpdate: () => invoke<void>("dismiss_update"),
  openReleasePage: (url: string) => invoke<void>("open_release_page", { url }),
  /** Downloads and checks the newest release, then closes the app for its installer. */
  installUpdate: () => invoke<void>("install_update"),
  takeUpdateOutcome: () => invoke<T.UpdateOutcome | null>("take_update_outcome"),

  // cooling guard
  getGuard: () => invoke<T.GuardView>("get_guard"),
  closeFanWarning: (id: string) => invoke<void>("close_fan_warning", { id }),
  cancelHeatShutdown: () => invoke<void>("cancel_heat_shutdown"),

  // other programs on the same lights / fans
  getRivals: () => invoke<T.Rival[]>("get_rivals"),
  dismissRival: (id: string) => invoke<void>("dismiss_rival", { id }),

  // settings backup
  saveBackup: (path: string) => invoke<void>("save_backup", { path }),
  readBackup: (path: string) => invoke<T.BackupPreview>("read_backup", { path }),
  restoreBackup: (path: string, parts: T.BackupSection[]) => invoke<{ undo: string; warning: string | null }>("restore_backup", { path, parts }),

  // hardware + telemetry
  getHardware: () => invoke<T.HardwareProfile>("get_hardware"),
  getHistory: () => invoke<T.TelemetrySample[]>("get_history"),
  openTelemetryWindow: () => invoke<void>("open_telemetry_window"),

  // battery (read-only)
  getBatteries: () => invoke<T.BatteryInfo[]>("get_batteries"),
  getHealth: () => invoke<T.SystemHealth>("get_health"),
  getDiskHealth: () => invoke<T.DiskHealth[]>("get_disk_health"),
  getNetwork: () => invoke<T.NetSnapshot>("get_network"),
  getNetApps: () => invoke<T.NetView>("get_net_apps"),
  getColorMode: () => invoke<T.ColorModeStatus>("get_color_mode"),
  getFirmware: () => invoke<T.FirmwareInfo>("get_firmware"),
  openVendorPage: (url: string) => invoke<void>("open_vendor_page", { url }),
  /** Runs powercfg /batteryreport and opens the HTML in the default browser. */
  openBatteryReport: () => invoke<void>("open_battery_report"),

  // sensor bridge + fans
  bridgeStatus: () => invoke<T.BridgeState>("bridge_status"),
  bridgeSummary: () => invoke<T.BridgeSummary>("bridge_summary"),
  bridgeStart: (elevated: boolean) => invoke<void>("bridge_start", { elevated }),
  bridgeStop: () => invoke<void>("bridge_stop"),
  getBridgeApproval: () => invoke<T.BridgeApproval>("get_bridge_approval"),
  setBridgeApproval: (on: boolean) => invoke<T.BridgeApproval>("set_bridge_approval", { on }),
  fanSet: (controlId: string, percent: number) => invoke<void>("fan_set", { controlId, percent }),
  fanAuto: (controlId: string) => invoke<void>("fan_auto", { controlId }),
  startFanTest: (controlId: string, kind: "find" | "measure") => invoke<void>("start_fan_test", { controlId, kind }),
  /** Ends the running test, or closes the result of the last one. */
  stopFanTest: () => invoke<void>("stop_fan_test"),
  getFanTest: () => invoke<T.FanTestView>("get_fan_test"),
  getFanCurves: () => invoke<T.FanCurve[]>("get_fan_curves"),
  saveFanCurve: (curve: T.FanCurve) => invoke<void>("save_fan_curve", { curve }),
  deleteFanCurve: (controlId: string) => invoke<void>("delete_fan_curve", { controlId }),

  /** Saves the preset in settings and applies it to every fan control. */
  setFanPreset: (preset: T.FanPreset) => invoke<void>("set_fan_preset", { preset }),
  /** Leaves the laptop EC's full-fan boost mode. */
  fanBoostOff: () => invoke<void>("fan_boost_off"),
  /** Applies keyboard lighting and stores it in settings.rgb. */
  rgbApply: (config: T.RgbConfig) => invoke<void>("rgb_apply", { config }),

  /** Called by the OSD window with its content size (CSS px) so the native window can hug it. */
  overlayResize: (width: number, height: number) => invoke<void>("overlay_resize", { width, height }),

  // settings
  getSettings: () => invoke<T.Settings>("get_settings"),
  saveSettings: (settings: T.Settings) => invoke<void>("save_settings", { settings }),

  // module A
  listGames: () => invoke<T.Game[]>("list_games"),
  scanGames: () => invoke<T.Game[]>("scan_games"),
  addManualGame: (exePath: string, name: string | null) =>
    invoke<T.Game>("add_manual_game", { exePath, name }),
  removeGame: (id: string) => invoke<void>("remove_game", { id }),
  optimizerState: () => invoke<T.OptimizerState>("optimizer_state"),
  listProcesses: () => invoke<T.ProcessInfo[]>("list_processes"),
  setProcessPriority: (pid: number, priority: T.PriorityClass) =>
    invoke<void>("set_process_priority", { pid, priority }),
  setProcessAffinity: (pid: number, mask: string) =>
    invoke<void>("set_process_affinity", { pid, mask }),
  getQuickProfile: () => invoke<T.QuickProfileView>("get_quick_profile"),
  chooseQuickProfile: (id: T.QuickProfileId) => invoke<void>("choose_quick_profile", { id }),
  editQuickProfile: (id: T.QuickProfileId, profile: T.QuickProfile) => invoke<void>("edit_quick_profile", { id, profile }),
  getBrightness: () => invoke<T.BrightnessView>("get_brightness"),
  /** Has the monitors read again; the answer comes as a `brightness` event. */
  rereadBrightness: () => invoke<void>("reread_brightness"),
  setBrightness: (key: string, percent: number) => invoke<void>("set_brightness", { key, percent }),
  /** Seconds to go; null = off. */
  getTurbo: () => invoke<number | null>("get_turbo"),
  toggleTurbo: () => invoke<boolean>("toggle_turbo"),
  toggleLights: () => invoke<boolean>("toggle_lights"),
  listPowerPlans: () => invoke<T.PowerPlan[]>("list_power_plans"),
  setPowerPlan: (guid: string) => invoke<void>("set_power_plan", { guid }),

  // module B
  listProfiles: (gameId: string) => invoke<T.ProfileList>("list_profiles", { gameId }),
  createProfile: (gameId: string, name: string, description: string) =>
    invoke<T.Profile>("create_profile", { gameId, name, description }),
  deleteProfile: (gameId: string, profileId: string) =>
    invoke<void>("delete_profile", { gameId, profileId }),
  /** profileId = null switches back to vanilla. */
  activateProfile: (gameId: string, profileId: string | null) =>
    invoke<T.ActivationReport>("activate_profile", { gameId, profileId }),
  openProfileFolder: (gameId: string, profileId: string) =>
    invoke<void>("open_profile_folder", { gameId, profileId }),
  /** Copies a file/folder into the profile; targetRel is the path relative to the game folder. */
  importIntoProfile: (gameId: string, profileId: string, sourcePath: string, targetRel: string) =>
    invoke<number>("import_into_profile", { gameId, profileId, sourcePath, targetRel }),
  takeSnapshot: (gameId: string) => invoke<number>("take_snapshot", { gameId }),
  captureChanges: (gameId: string, profileId: string) =>
    invoke<T.CaptureReport>("capture_changes", { gameId, profileId }),
  getConfigPaths: (gameId: string) => invoke<string[]>("get_config_paths", { gameId }),
  suggestConfigPaths: (gameId: string) => invoke<string[]>("suggest_config_paths", { gameId }),
  setConfigPaths: (gameId: string, paths: string[]) =>
    invoke<void>("set_config_paths", { gameId, paths }),
  backupConfigs: (gameId: string, label: string) =>
    invoke<T.ConfigBackup>("backup_configs", { gameId, label }),
  listConfigBackups: (gameId: string) => invoke<T.ConfigBackup[]>("list_config_backups", { gameId }),
  restoreConfigBackup: (gameId: string, backupId: string) =>
    invoke<number>("restore_config_backup", { gameId, backupId }),
  deleteConfigBackup: (gameId: string, backupId: string) =>
    invoke<void>("delete_config_backup", { gameId, backupId }),
  analyzeLogs: (gameId: string) => invoke<T.LogFinding[]>("analyze_logs", { gameId }),

  // module C
  startBenchmark: (seconds: number, label: string) =>
    invoke<void>("start_benchmark", { seconds, label }),
  stopBenchmark: () => invoke<void>("stop_benchmark"),
  benchmarkState: () => invoke<T.BenchmarkState>("benchmark_state"),
  listBenchmarks: () => invoke<T.BenchmarkSummary[]>("list_benchmarks"),
  getBenchmark: (id: string) => invoke<T.BenchmarkResult>("get_benchmark", { id }),
  deleteBenchmark: (id: string) => invoke<void>("delete_benchmark", { id }),
  openBenchmarkFolder: () => invoke<void>("open_benchmark_folder"),
};

/** All commands reject with a human-readable string. */
/** A failed command as text for the user, translated when it is a known backend message. */
export function errText(e: unknown): string {
  return tb(typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e));
}

export const events = {
  telemetry: (cb: (s: T.TelemetrySample) => void): Promise<UnlistenFn> =>
    listen<T.TelemetrySample>("telemetry", (e) => cb(e.payload)),
  optimizer: (cb: (s: T.OptimizerState) => void): Promise<UnlistenFn> =>
    listen<T.OptimizerState>("optimizer", (e) => cb(e.payload)),
  benchmark: (cb: (s: T.BenchmarkState) => void): Promise<UnlistenFn> =>
    listen<T.BenchmarkState>("benchmark", (e) => cb(e.payload)),
  /** Fired when a benchmark finishes and has been saved; payload is the new id. */
  benchmarkDone: (cb: (id: string) => void): Promise<UnlistenFn> =>
    listen<string>("benchmark-done", (e) => cb(e.payload)),
  /** Settings changed outside the UI (tray menu, fan preset, RGB). */
  settings: (cb: (s: T.Settings) => void): Promise<UnlistenFn> =>
    listen<T.Settings>("settings", (e) => cb(e.payload)),
  /** A game session was saved. */
  sessions: (cb: () => void): Promise<UnlistenFn> => listen("sessions", () => cb()),
  osdBlocked: (cb: (game: string | null) => void): Promise<UnlistenFn> =>
    listen<string | null>("osd-blocked", (e) => cb(e.payload)),
  rivals: (cb: (r: T.Rival[]) => void): Promise<UnlistenFn> => listen<T.Rival[]>("rivals", (e) => cb(e.payload)),
  brightness: (cb: (v: T.BrightnessView) => void): Promise<UnlistenFn> => listen<T.BrightnessView>("brightness", (e) => cb(e.payload)),
  turbo: (cb: (left: number | null) => void): Promise<UnlistenFn> => listen<number | null>("turbo", (e) => cb(e.payload)),
  guard: (cb: (g: T.GuardView) => void): Promise<UnlistenFn> => listen<T.GuardView>("guard", (e) => cb(e.payload)),
  /** Download of a new version, 0–100. */
  update: (cb: (u: T.UpdateState) => void): Promise<UnlistenFn> => listen<T.UpdateState>("update", (e) => cb(e.payload)),
  colorMode: (cb: (s: T.ColorModeStatus) => void): Promise<UnlistenFn> =>
    listen<T.ColorModeStatus>("color-mode", (e) => cb(e.payload)),
  games: (cb: (g: T.Game[]) => void): Promise<UnlistenFn> =>
    listen<T.Game[]>("games", (e) => cb(e.payload)),
};
