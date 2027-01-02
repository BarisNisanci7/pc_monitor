// IPC contract between the Rust backend and the React frontend.
// Every struct on the Rust side is serialized with serde(rename_all = "camelCase").

import { t } from "./i18n";

export type CpuTopologyKind = "dualCcdX3d" | "multiCcd" | "hybrid" | "uniform";
export type CoreGroupKind = "vcache" | "frequency" | "performance" | "efficiency" | "all";

export interface CoreGroup {
  id: string;
  label: string;
  kind: CoreGroupKind;
  /** Affinity mask as a hex string (e.g. "0xffff"). */
  mask: string;
  logicalCpus: number[];
  l3Kb: number | null;
}

export interface CpuInfo {
  brand: string;
  vendor: string;
  physicalCores: number;
  logicalCores: number;
  topology: CpuTopologyKind;
  groups: CoreGroup[];
  /** Mask a game is steered to (CCD0 / P-cores); null when no steering applies. */
  gameMask: string | null;
  /** Mask background apps are steered to (CCD1 / E-cores); null when none. */
  backgroundMask: string | null;
  baseMhz: number;
}

export type GpuVendor = "nvidia" | "amd" | "intel" | "other";

export interface GpuInfo {
  name: string;
  vendor: GpuVendor;
  vramMb: number | null;
  driver: string | null;
  /** true when detailed NVML telemetry is available for this GPU. */
  nvml: boolean;
}

export interface MonitorInfo {
  name: string;
  width: number;
  height: number;
  refreshHz: number;
  /** Rates offered at the current resolution, ascending. */
  refreshRates: number[];
  primary: boolean;
}

export interface DiskInfo {
  name: string;
  mount: string;
  kind: string;
  totalGb: number;
  freeGb: number;
}

export interface HardwareProfile {
  hostname: string;
  osName: string;
  osVersion: string;
  systemVendor: string;
  systemModel: string;
  boardVendor: string;
  boardModel: string;
  biosVersion: string;
  cpu: CpuInfo;
  gpus: GpuInfo[];
  memoryTotalMb: number;
  monitors: MonitorInfo[];
  disks: DiskInfo[];
  isAdmin: boolean;
  isLaptop: boolean;
}

// ---------- Battery (polled; empty on desktops) ----------

export type BatteryState = "charging" | "discharging" | "full" | "idle";

export interface BatteryInfo {
  name: string;
  manufacturer: string;
  /** Driver chemistry code, e.g. "LION". */
  chemistry: string;
  designMwh: number | null;
  fullMwh: number | null;
  remainingMwh: number | null;
  cycleCount: number | null;
  voltageMv: number | null;
  /** Positive while charging, negative while discharging. */
  rateMw: number | null;
  onAc: boolean;
  state: BatteryState;
  /** Full-charge capacity as % of design capacity. */
  healthPct: number | null;
  chargePct: number | null;
  /** To empty while discharging, to full while charging. */
  minutesLeft: number | null;
}

// ---------- Telemetry (event "telemetry", 1 Hz) ----------

export interface CpuSample {
  usage: number; // 0-100
  perCore: number[]; // 0-100 per logical CPU
  freqMhz: number;
  tempC: number | null; // needs the sensor bridge
  powerW: number | null; // needs the sensor bridge
}

export interface GpuSample {
  name: string;
  usage: number | null;
  memUsedMb: number | null;
  memTotalMb: number | null;
  tempC: number | null;
  hotspotC: number | null;
  powerW: number | null;
  fanPct: number | null;
  fanRpm: number | null;
  coreClockMhz: number | null;
  memClockMhz: number | null;
}

export interface FpsSample {
  pid: number;
  process: string;
  fps: number;
  low1: number; // 1% low over the last ~10 s
  frametimeMs: number;
}

export interface FanReading {
  id: string;
  name: string;
  rpm: number | null;
  percent: number | null;
}

export interface ProcSample {
  pid: number;
  name: string;
  cpu: number; // % of total CPU
  memMb: number;
}

export interface TelemetrySample {
  t: number; // unix ms
  cpu: CpuSample;
  mem: { usedMb: number; totalMb: number };
  gpu: GpuSample | null;
  fps: FpsSample | null;
  fans: FanReading[];
  procs: ProcSample[];
  game: { id: string; name: string; pid: number } | null;
  /** CPU limits during this sample (needs the sensor bridge with limit support). */
  limits: { powerLimitW: number | null; reason: "thermal" | "power" | "current" | null } | null;
}

// ---------- Sensor bridge (elevated helper: LibreHardwareMonitor + fan control + ETW FPS) ----------

export type BridgeStatus = "stopped" | "starting" | "running" | "error" | "missing";

export interface Sensor {
  id: string;
  hardware: string;
  hardwareType: string; // Cpu, GpuNvidia, Motherboard, SuperIO, Storage, Memory, Battery, EmbeddedController...
  name: string;
  kind: string; // Temperature, Fan, Load, Power, Voltage, Clock, Control, Data, Level...
  value: number | null;
  min: number | null;
  max: number | null;
}

export type FanMode = "auto" | "manual" | "curve";

export interface FanControl {
  id: string;
  hardware: string;
  name: string;
  percent: number | null;
  rpm: number | null;
  mode: FanMode;
  /** "lhm" = motherboard/GPU control via LibreHardwareMonitor, "uniwill" / "clevo" = laptop EC. */
  backend: string;
}

export type FanPhase = "find" | "top" | "stop" | "climb" | "kick";
export type FanOutcome = "found" | "measured" | "noSpin" | "noControl" | "noRestart" | "hot" | "cancelled" | "lost";

/** The fan being tried out, or how the last try ended. */
export interface FanTestView {
  running: { id: string; phase: FanPhase; percent: number; rpm: number | null } | null;
  ended: { id: string; outcome: FanOutcome } | null;
}

/** What every page shows of the bridge. */
/** unavailable: Windows never asks, or always must; stale: asks once more after an update. */
export type BridgeApproval = "unavailable" | "off" | "on" | "stale";

export interface BridgeSummary {
  status: BridgeStatus;
  elevated: boolean;
  /** Why it is not working. */
  message: string | null;
}

export interface BridgeState {
  status: BridgeStatus;
  elevated: boolean;
  message: string | null;
  sensors: Sensor[];
  controls: FanControl[];
  fpsAvailable: boolean;
  /** Laptop EC backend detected on this machine but not enabled / enabled. */
  ecBackend: string | null;
  ecEnabled: boolean;
  /** Keyboard lighting reachable through the bridge; null when none was detected. */
  rgb: RgbState | null;
  /** Laptop EC "full fan" boost mode: true = both fans pinned at maximum; null = unknown. */
  fanBoost: boolean | null;
  /** AMD Precision Boost limits from the SMU PM table (needs the elevated bridge + PawnIO); null when unavailable. */
  cpuLimits: CpuLimits | null;
  /** Night fan limit in force right now, %. */
  fanLimit: number | null;
}

export interface LimitPair {
  limit: number;
  value: number;
}

export type LimitReason = "pl1" | "pl2" | "thermal" | "prochot";

export interface CpuLimits {
  vendor: "amd" | "intel";
  /** AMD SMU PM table version. */
  tableVersion: string | null;
  /** AMD: package power, W. */
  ppt: LimitPair | null;
  /** AMD: sustained current, A. */
  tdc: LimitPair | null;
  /** AMD: peak current, A. */
  edc: LimitPair | null;
  /** Thermal limit, °C. */
  thm: LimitPair | null;
  /** Intel: long-term power limit; value = package power, W. */
  pl1: LimitPair | null;
  /** Intel: short-term (boost) power limit; value = package power, W. */
  pl2: LimitPair | null;
  /** Intel: PL1 averaging window (tau), s. */
  pl1WindowS: number | null;
  pl1Enabled: boolean | null;
  pl2Enabled: boolean | null;
  /** Intel: limits locked by the BIOS until reboot. */
  locked: boolean | null;
  /** Intel: what currently holds the CPU back. */
  reasons: LimitReason[];
  /** Intel: RAPL MSR copy of the limits. */
  msr: LimitCopy | null;
  /** Intel: MMIO (MCHBAR) copy of the limits; the CPU enforces the lower of the two. */
  mmio: LimitCopy | null;
  /** Intel: package power held flat under full load below every known limit, W. */
  observedCapW: number | null;
  /** Intel laptops (Uniwill): CPU power limits held by the EC / OEM power mode, W. */
  ec: { pl1: number | null; pl2: number | null; pl4: number | null } | null;
}

export interface LimitCopy {
  pl1: number;
  pl2: number;
  pl1Enabled: boolean;
  pl2Enabled: boolean;
}

export type RgbMode = "static" | "rainbow" | "temperature" | "breathing" | "off";

export interface RgbConfig {
  mode: RgbMode;
  r: number; // 0-255
  g: number;
  b: number;
  brightness: number; // 0..maxBrightness
  /** Temperature mode colour stops, rising; null/absent = DEFAULT_TEMP_STOPS. */
  tempStops?: TempStop[] | null;
  /** Speed of the moving modes, 1 (slow) to 5 (fast); absent = LIGHT_SPEED_NORMAL. */
  speed?: number;
}

export const LIGHT_SPEED_NORMAL = 3;
export const LIGHT_SPEED_MAX = 5;

/** Whether the effect speed does anything: laptop keyboards run the rainbow at a fixed speed of their own. */
export const hasLightSpeed = (mode: RgbMode, kind: string | undefined) =>
  mode === "breathing" || mode === "temperature" || (mode === "rainbow" && (kind === "rgb-fusion2" || kind === "msi-mystic-light"));

export interface TempStop {
  tempC: number;
  r: number;
  g: number;
  b: number;
}

/** Same as default_temp_stops() in src-tauri/src/automation.rs. */
export const DEFAULT_TEMP_STOPS: TempStop[] = [
  { tempC: 45, r: 0, g: 90, b: 255 },
  { tempC: 60, r: 0, g: 255, b: 110 },
  { tempC: 75, r: 255, g: 200, b: 0 },
  { tempC: 88, r: 255, g: 0, b: 0 },
];
export const TEMP_STOPS_MIN = 2;
export const TEMP_STOPS_MAX = 6;

/** Same rules as validate_temp_stops() on the Rust side; returns the problem or null. */
export function tempStopsError(stops: TempStop[]): string | null {
  if (stops.length < TEMP_STOPS_MIN || stops.length > TEMP_STOPS_MAX) return t("{min} ile {max} arası renk durağı olmalı", { min: TEMP_STOPS_MIN, max: TEMP_STOPS_MAX });
  if (stops.some((s) => !Number.isFinite(s.tempC) || s.tempC < 0 || s.tempC > 120)) return t("Sıcaklıklar 0 ile 120 °C arasında olmalı");
  if (stops.some((s, i) => i > 0 && s.tempC <= stops[i - 1].tempC)) return t("Sıcaklıklar küçükten büyüğe ve birbirinden farklı olmalı");
  return null;
}

export interface RgbState {
  supported: boolean;
  /** "uniwill-1zone" = single-zone laptop keyboard driven by the EC; "clevo-3zone" = Clevo keyboard via the OEM DCHU interface (all zones one colour); "rgb-fusion2" = Gigabyte board / case lighting (USB); "msi-mystic-light" = MSI board / case lighting (USB). */
  kind: string;
  product?: string | null;
  maxBrightness: number;
  r: number;
  g: number;
  b: number;
  brightness: number;
  rainbow: boolean;
}

/** "custom" = the per-fan curves / manual values; the others drive every fan control. */
export type FanPreset = "auto" | "silent" | "balanced" | "performance" | "max" | "custom";

/** Curve source: the hotter of CPU and GPU instead of one sensor. */
export const HOTTEST = "hottest";

export interface FanCurve {
  controlId: string;
  enabled: boolean;
  /** A sensor id, or HOTTEST. */
  sourceSensorId: string;
  /** [temperature °C, fan %] pairs sorted by temperature. */
  points: [number, number][];
  hysteresisC: number;
}

// ---------- Settings ----------

export type PriorityClass = "idle" | "belowNormal" | "normal" | "aboveNormal" | "high" | "realtime";

export interface Settings {
  autoOptimize: boolean;
  /** The welcome screen has been answered. */
  welcomed: boolean;
  toldTray: boolean;
  /** "none" leaves the power plan alone; otherwise a power scheme GUID. */
  powerPlanOnGame: string;
  gamePriority: PriorityClass;
  pinGameToPreferred: boolean;
  backgroundApps: string[]; // exe names, lowercase (e.g. "chrome.exe")
  backgroundPriority: PriorityClass;
  pinBackground: boolean;
  startBridgeOnLaunch: boolean;
  bridgeElevated: boolean;
  ecFanControl: boolean; // experimental laptop EC fan control
  benchmarkHotkey: string; // e.g. "Ctrl+Alt+B"
  benchmarkSeconds: number;
  minimizeToTray: boolean;
  fanPreset: FanPreset;
  /** Preset forced while a game session is active; "none" keeps fanPreset. */
  gameFanPreset: FanPreset | "none";
  /** Toast when the temperature stays above this; 0 disables. */
  tempAlertCpuC: number;
  tempAlertGpuC: number;
  /** Start with Windows (minimized to the tray). */
  autostart: boolean;
  /** Last applied keyboard lighting; re-applied when the bridge connects. */
  rgb: RgbConfig | null;
  /** On-screen display shown on top of games. */
  overlay: OverlayConfig;
  /** Ask GitHub for a newer release at start-up. */
  checkUpdates: boolean;
  /** Release the user chose to skip. */
  skippedUpdate: string;
  /** Write every telemetry sample to a daily CSV. */
  sensorLog: boolean;
  /** Keep the load of the processor, graphics card and memory for 30 days. */
  loadHistory: boolean;
  /** Notify once per game session when the CPU stays throttled. */
  throttleAlert: boolean;
  gameSummaryAlert: boolean;
  coolingAlert: boolean;
  newAppAlert: boolean;
  /** Notify when Windows writes down a hardware error. */
  hardwareAlert: boolean;
  /** Host the network card pings; empty = no ping. */
  pingHost: string;
  /** Read the Wi-Fi name, standard and rates; Windows asks for location access. */
  wifiDetails: boolean;
  /** Per-app upload limits and internet blocks. */
  netRules: NetRule[];
  /** Screen colour mode through the gamma ramp. */
  displayColorMode: DisplayColorMode;
  /** Key remaps and macros. */
  keys: KeysConfig;
  /** Telemetry panel widgets and their sizes. */
  panelLayout: PanelLayout;
  /** UI language. */
  language: "tr" | "en";
  /** Laptop: power plan / refresh rate per power source. */
  powerSource: PowerSourceConfig;
  /** Lights off while locked, when idle or during set hours. */
  lightSchedule: LightSchedule;
  /** Per-game fan preset / lighting, by game id. */
  gameLooks: Record<string, GameLook>;
  /** Swallow the Windows keys while a game is in front. */
  blockWinKeyInGame: boolean;
  /** Windows notifications off for the length of a game session. */
  muteNotificationsInGame: boolean;
  /** Programs (executable names) not to warn about. */
  ignoredRivals: string[];
  guard: GuardConfig;
  fanNight: NightLimit;
  /** Names and measurements of fans, by control id. */
  fanInfo: Record<string, FanInfo>;
  quickProfiles: Record<QuickProfileId, QuickProfile> & { chosen: QuickProfileId | "" };
  shortcuts: Shortcuts;
  /** Lights switched off for now (tray, shortcut); `rgb` keeps what they go back to. */
  lightsOff: boolean;
}

/** Global shortcuts such as "Ctrl+Alt+P"; "" = none. */
export interface Shortcuts {
  nextProfile: string;
  turbo: string;
  lights: string;
}

export type QuickProfileId = "silent" | "balanced" | "performance";

/** What one click sets; "none" / null = leave alone. */
export interface QuickProfile {
  fanPreset: FanPreset | "none";
  /** Power plan GUID. */
  powerPlan: string;
  rgb: RgbConfig | null;
  /** Percent by monitor key; empty = leave alone. */
  brightness: Record<string, number>;
}

export interface BrightnessView {
  screens: { key: string; name: string; percent: number }[];
  /** Screens whose brightness can't be controlled. */
  others: number;
  /** Names of the monitors that did not take the last change. */
  failed: string[];
  /** A change is still on its way. */
  busy: boolean;
}

export interface QuickProfileView {
  /** Null once anything the profile set was changed. */
  active: QuickProfileId | null;
  /** Parts the running game overrides until it ends. */
  waiting: ("fans" | "plan" | "lights")[];
}

export interface FanInfo {
  /** The user's own name; empty = the board's. */
  name: string;
  /** Lowest setting it starts turning at, %; 0 = it never stops; null = not measured. */
  startPercent: number | null;
  maxRpm: number | null;
}

/** Quiet hours for the fans: the most our presets and curves run them at. */
export interface NightLimit {
  enabled: boolean;
  /** "HH:MM" local time; may cross midnight. */
  from: string;
  to: string;
  /** 30–90 */
  maxPercent: number;
}

/** Cooling guard: stopped fans, and what happens at critical heat. */
export interface GuardConfig {
  fanAlert: boolean;
  /** Fan ids not to warn about. */
  ignoredFans: string[];
  /** Every fan at 100 % while a part is critically hot. */
  boost: boolean;
  /** Critical temperatures (70–110 °C); 0 = not watched. */
  cpuC: number;
  gpuC: number;
  shutdown: boolean;
  /** 1–30 */
  shutdownMinutes: number;
}

export interface GuardView {
  stopped: { id: string; name: string; pump: boolean }[];
  /** The part all fans are at full speed for. */
  boosting: "cpu" | "gpu" | null;
  shuttingDown: boolean;
}

/** A game's own fans and lights while it runs. fanPreset "none" = the general in-game preset; rgb null = usual lighting. */
export interface GameLook {
  fanPreset: FanPreset | "none";
  rgb: RgbConfig | null;
}

export interface LightSchedule {
  offWhenLocked: boolean;
  /** Minutes without keyboard / mouse input; 0 = never. */
  idleMinutes: number;
  hoursEnabled: boolean;
  /** "HH:MM" local time; may cross midnight. */
  offFrom: string;
  offTo: string;
}

/** "none" / 0 leave that setting alone. */
export interface PowerSourceConfig {
  enabled: boolean;
  acPlan: string;
  batteryPlan: string;
  acRefreshHz: number;
  batteryRefreshHz: number;
}

export interface UpdateInfo {
  version: string;
  current: string;
  url: string;
  notes: string;
  /** Installer size when the app can install it by itself; null = only the page. */
  installMb: number | null;
}

export interface UpdateState {
  info: UpdateInfo | null;
  checking: boolean;
  /** How the last check went. */
  lastResult: "none" | "upToDate" | "found" | "error";
  error: string | null;
  /** Put aside ("Sonra") until the next start or a newer version. */
  dismissed: boolean;
  /** Percent downloaded while a new version is being installed. */
  installing: number | null;
}

/** How the update that restarted the app went. */
export interface UpdateOutcome {
  version: string;
  ok: boolean;
}

/** Another running program that drives lights or fans we drive too. */
export interface Rival {
  /** Executable name, as kept in settings.ignoredRivals. */
  id: string;
  name: string;
  lights: boolean;
  fans: boolean;
}

export type BackupSection = "general" | "fans" | "lights" | "keys" | "network" | "display" | "games";

export interface BackupPreview {
  version: string;
  createdAt: number;
  sameMachine: boolean;
  cpu: string;
  fanCurves: number;
  netRules: number;
  macros: number;
  games: number;
}

// ---------- On-screen display (OSD) ----------

export type OverlayItemId =
  | "fps"
  | "low1"
  | "frametime"
  | "cpuUsage"
  | "cpuTemp"
  | "cpuPower"
  | "cpuFreq"
  | "gpuUsage"
  | "gpuTemp"
  | "gpuHotspot"
  | "gpuPower"
  | "gpuClock"
  | "vram"
  | "ram"
  | "fan"
  | "clock"
  | "game";

export interface OverlayItem {
  /** One of OverlayItemId; unknown ids are ignored by the renderer. */
  id: string;
  enabled: boolean;
  /** Draw a small history graph next to the value (where it makes sense). */
  graph: boolean;
}

export type OverlayPosition =
  | "topLeft"
  | "topCenter"
  | "topRight"
  | "bottomLeft"
  | "bottomCenter"
  | "bottomRight";

export interface OverlayConfig {
  enabled: boolean;
  /** Only show while a game session is active or frames are being measured. */
  onlyInGame: boolean;
  position: OverlayPosition;
  /** Distance from the screen edge in pixels. */
  offsetX: number;
  offsetY: number;
  /** Index into HardwareProfile.monitors. */
  monitor: number;
  layout: "vertical" | "horizontal";
  /** Text scale, 0.6 – 2.5. */
  scale: number;
  /** Background plate opacity, 0 – 1. */
  bgOpacity: number;
  /** Accent / value colour as #rrggbb. */
  color: string;
  showLabels: boolean;
  /** Tint temperatures and usage amber / red as they climb. */
  colorByValue: boolean;
  /** Global shortcut that toggles `enabled`; "" = none. */
  hotkey: string;
  /** Rendered in this order. */
  items: OverlayItem[];
}

// ---------- Module A: games + optimizer ----------

export type GameSource = "steam" | "epic" | "gog" | "xbox" | "manual";

export interface Game {
  id: string;
  name: string;
  source: GameSource;
  installDir: string;
  exe: string | null;
  running: boolean;
}

export interface OptimizerLogEntry {
  t: number;
  level: "info" | "warn" | "error";
  msg: string;
}

export interface OptimizerState {
  enabled: boolean;
  session: {
    gameId: string;
    gameName: string;
    pids: number[];
    startedAt: number;
    actions: string[];
  } | null;
  log: OptimizerLogEntry[];
}

export interface ProcessInfo {
  pid: number;
  name: string;
  exe: string | null;
  cpu: number;
  memMb: number;
  priority: PriorityClass | null;
  affinity: string | null; // hex mask, null if not accessible
}

export interface PowerPlan {
  guid: string;
  name: string;
  active: boolean;
}

// ---------- Module B: profiles, config backups, mod logs ----------

export interface Profile {
  id: string;
  name: string;
  description: string;
  createdAt: number;
  fileCount: number;
  sizeMb: number;
}

export interface ProfileList {
  profiles: Profile[];
  /** null = vanilla (no profile linked into the game folder). */
  activeId: string | null;
  hasSnapshot: boolean;
}

export interface ActivationReport {
  linkedDirs: number;
  linkedFiles: number;
  copiedFiles: number;
  backedUp: number;
  restored: number;
  warnings: string[];
}

export interface CaptureReport {
  moved: number;
  changed: string[]; // files that differ from the vanilla snapshot (left untouched)
}

export interface ConfigBackup {
  id: string;
  label: string;
  createdAt: number;
  fileCount: number;
  sizeKb: number;
}

export interface LogFinding {
  file: string;
  severity: "error" | "warning" | "info";
  title: string;
  detail: string;
  line: string;
  lineNo: number;
}

// ---------- Module C: benchmark ----------

export interface BenchmarkState {
  running: boolean;
  elapsedS: number;
  totalS: number;
  label: string;
}

export interface FpsStats {
  avg: number;
  min: number;
  max: number;
  low1: number;
  low01: number;
  p50Ms: number;
  p95Ms: number;
  p99Ms: number;
  frames: number;
}

export interface BenchmarkSampleRow {
  t: number; // seconds from start
  fps: number | null;
  cpu: number;
  gpu: number | null;
  cpuTempC: number | null;
  gpuTempC: number | null;
  gpuPowerW: number | null;
  cpuPowerW: number | null;
  vramMb: number | null;
  ramMb: number;
}

export interface BenchmarkSummary {
  id: string;
  label: string;
  game: string | null;
  createdAt: number;
  durationS: number;
  fps: FpsStats | null;
  avgCpu: number;
  avgGpu: number | null;
  maxCpuTempC: number | null;
  maxGpuTempC: number | null;
  avgGpuPowerW: number | null;
}

export interface BenchmarkResult extends BenchmarkSummary {
  samples: BenchmarkSampleRow[];
  /** Frame times in ms (downsampled to at most ~4000 points for plotting). */
  frametimes: number[];
}

// ---------- Disk health (NVMe health log; no admin needed) ----------

export interface NvmeHealth {
  criticalWarning: number;
  tempC: number | null;
  availableSparePct: number;
  spareThresholdPct: number;
  /** Share of the rated write endurance used; may pass 100. */
  percentageUsed: number;
  dataReadGb: number;
  dataWrittenGb: number;
  powerCycles: number;
  powerOnHours: number;
  unsafeShutdowns: number;
  mediaErrors: number;
}

export interface DiskHealth {
  index: number;
  model: string;
  serial: string;
  firmware: string;
  bus: string;
  nvme: NvmeHealth | null;
  verdict: "good" | "warning" | "bad" | "unknown";
  notes: string[];
}

// ---------- System health ----------

export interface PcieLink {
  gen: number;
  width: number;
  /** What the device itself can do. */
  ownGen: number;
  ownWidth: number;
  state: "ok" | "slow" | "narrow" | "idle" | "limited";
}

export interface HardwareErrors {
  part: "cpu" | "memory" | "pcie" | "other";
  fatal: boolean;
  count: number;
  last: number;
}

export interface SystemHealth {
  memory: { kind: string; modules: number; speed: number; rated: number | null; slow: boolean } | null;
  gpus: { name: string; rebar: boolean | null; rebarExpected: boolean; link: PcieLink | null }[];
  ssds: { name: string; link: PcieLink }[];
  secureBoot: boolean | null;
  tpm: string | null;
  /** Of the last 30 days; null = the event log could not be read. */
  errors: HardwareErrors[] | null;
}

// ---------- Network ----------

export interface NetAdapter {
  index: number;
  name: string;
  description: string;
  kind: "wifi" | "ethernet" | "other";
  connected: boolean;
  linkMbps: number | null;
  /** Bytes per second since the previous reading. */
  rxBps: number | null;
  txBps: number | null;
  rxTotal: number;
  txTotal: number;
}

/** One played session, as listed; compared with the game's earlier sessions. */
export interface GameSessionSummary {
  id: string;
  gameId: string;
  game: string;
  startedAt: number;
  endedAt: number;
  playedS: number;
  /** Of the time actually played. */
  fps: { avg: number; low1: number } | null;
  /** Seconds of menus and loading screens left out of fps; null = recorded before they were told apart. */
  skippedS: number | null;
  /** What limited the frame rate; null when it could not be told, missing in older sessions. */
  bound?: { by: "gpu" } | { by: "cpu" } | { by: "cap"; fps: number } | { by: "mixed" } | null;
  avgCpu: number | null;
  avgGpu: number | null;
  avgCpuTempC: number | null;
  maxCpuTempC: number | null;
  avgGpuTempC: number | null;
  maxGpuTempC: number | null;
  avgCpuPowerW: number | null;
  avgGpuPowerW: number | null;
  /** Seconds the CPU was held back; null when the limits could not be read. */
  limited: { thermal: number; power: number; current: number } | null;
  fpsDelta: number | null;
  usualFps: number | null;
}

export interface GameSession extends Omit<GameSessionSummary, "fpsDelta" | "usualFps"> {
  /** One point per minute. */
  series: {
    fps: number | null;
    cpuTempC: number | null;
    gpuTempC: number | null;
    /** Load in %; missing in sessions from before it was kept. */
    cpu?: number | null;
    gpu?: number | null;
    ram?: number | null;
  }[];
}

/** Columns of `LoadHistory.series` and `LoadHistory.stats` (loadlog.rs). */
export const LOAD = { cpu: 0, gpu: 1, ram: 2, vram: 3, cpuTemp: 4, gpuTemp: 5, cpuPower: 6, gpuPower: 7, fps: 8 } as const;

/** A stretch of the load history; times are unix seconds. */
export interface LoadHistory {
  from: number;
  to: number;
  bucketS: number;
  series: (number | null)[][];
  stats: { avg: number | null; max: number | null }[];
  games: { name: string; from: number; to: number }[];
  recordedS: number;
}

export interface ProgramUse {
  name: string;
  cpuAvg: number;
  cpuMax: number;
  memAvgMb: number;
  memMaxMb: number;
}

export interface CoolingHealth {
  part: "cpu" | "gpu";
  state: "collecting" | "ok" | "warmer";
  /** Now minus the first weeks, at the same load. */
  diffC: number | null;
  days: number;
  needDays: number;
  readings: number;
  trend: { day: number; diffC: number }[];
}

export interface NewAppsView {
  /** Unix ms; 0 = no traffic seen yet, null = learning is over. */
  learningUntil: number | null;
  apps: { name: string; path: string | null; at: number; remote: string | null }[];
}

export interface NetSnapshot {
  adapters: NetAdapter[];
  pingHost: string;
  pingMs: number | null;
  pingError: string | null;
  wifi: WifiInfo | null;
  /** The running game's server, when the bridge sees its traffic. */
  game: GameNet | null;
}

export interface WifiInfo {
  adapter: string;
  /** Null when not asked for (settings.wifiDetails) or withheld (location access off). */
  ssid: string | null;
  /** 0–100 */
  signal: number | null;
  rssiDbm: number | null;
  channel: number | null;
  band: string | null;
  standard: string | null;
  rxMbps: number | null;
  txMbps: number | null;
  locationBlocked: boolean;
}

export interface GameNet {
  game: string;
  process: string;
  remote: string;
  port: number;
  proto: string;
  rxBps: number;
  txBps: number;
  /** Many game servers do not answer ping. */
  pingMs: number | null;
}

/** A remote endpoint that had traffic within the last minute. */
export interface NetConn {
  addr: string;
  /** The name it was looked up by, when Windows' DNS client saw the lookup. */
  host: string | null;
  port: number;
  proto: "tcp" | "udp";
  /** False for an address on the local network. */
  public: boolean;
  rxBps: number;
  txBps: number;
  rxTotal: number;
  txTotal: number;
}

export interface NetApp {
  pid: number;
  name: string;
  path: string | null;
  rxBps: number;
  txBps: number;
  rxTotal: number;
  txTotal: number;
  connections: number;
  remote: string | null;
  remoteHost: string | null;
  remotePort: number;
  proto: "tcp" | "udp" | null;
  /** The endpoints with the most data; connsTotal also counts those left out. */
  conns: NetConn[];
  connsTotal: number;
}

export interface NetRulesStatus {
  busy: boolean;
  applied: number;
  error: string | null;
}

export interface NetView {
  running: boolean;
  elevated: boolean;
  available: boolean;
  error: string | null;
  apps: NetApp[];
  rules: NetRulesStatus | null;
}

export interface NetRule {
  /** Executable file name ("steam.exe"). */
  app: string;
  /** Full path, needed to block the internet. */
  path: string;
  /** Upload limit in kbit/s. */
  uploadKbps: number | null;
  blocked: boolean;
  /** Only while a game session runs. */
  inGameOnly: boolean;
}

// ---------- Screen colour mode ----------

export type DisplayColorMode = "standard" | "reading" | "warm" | "night";

export interface ColorModeStatus {
  mode: string;
  /** 0–1; below 1 when Windows only accepted a milder ramp. */
  strength: number;
  error: string | null;
}

// ---------- Key remaps and macros ----------

export interface KeyRemap {
  from: number;
  /** 0 = the key does nothing. */
  to: number;
}

export type MacroStep =
  | { kind: "key"; vk: number; mods?: number }
  | { kind: "text"; text: string }
  | { kind: "delay"; ms: number };

export interface Macro {
  id: string;
  name: string;
  enabled: boolean;
  /** Hotkey: virtual-key code + modifier bits (1 Ctrl, 2 Alt, 4 Shift, 8 Win). */
  vk: number;
  mods: number;
  steps: MacroStep[];
}

export interface KeysConfig {
  remapsEnabled: boolean;
  remaps: KeyRemap[];
  macrosEnabled: boolean;
  macros: Macro[];
}

// ---------- Drivers and BIOS ----------

export interface DriverInfo {
  category: "gpu" | "net" | "audio" | "bluetooth" | "storage" | "chipset";
  device: string;
  version: string;
  /** YYYY-MM-DD */
  date: string | null;
  provider: string;
  updateUrl: string | null;
  /** Devices this driver package covers (chipset rows are grouped). */
  count: number;
}

export interface FirmwareInfo {
  biosVendor: string;
  biosVersion: string;
  biosDate: string | null;
  systemVendor: string;
  systemModel: string;
  supportUrl: string | null;
  drivers: DriverInfo[];
}

// ---------- Telemetry panel layout ----------

export type PanelWidgetId = "fps" | "cpu" | "gpu" | "memory" | "temps" | "power" | "fans" | "cores" | "network" | "clock";

export interface PanelWidget {
  id: PanelWidgetId;
  /** Width and height in grid cells. */
  w: number;
  h: number;
}

export interface PanelLayout {
  columns: number;
  widgets: PanelWidget[];
}

/** A state file that could not be read at startup (moved aside, restored from its backup if possible). */
export interface LoadProblem {
  file: string;
  restored: boolean;
  savedAs: string | null;
}
