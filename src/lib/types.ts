// IPC contract between the Rust backend and the React frontend.
// Every struct on the Rust side is serialized with serde(rename_all = "camelCase").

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

export type RgbMode = "static" | "rainbow" | "temperature" | "off";

export interface RgbConfig {
  mode: RgbMode;
  r: number; // 0-255
  g: number;
  b: number;
  brightness: number; // 0..maxBrightness
  /** Temperature mode colour stops, rising; null/absent = DEFAULT_TEMP_STOPS. */
  tempStops?: TempStop[] | null;
}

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
  if (stops.length < TEMP_STOPS_MIN || stops.length > TEMP_STOPS_MAX) return `${TEMP_STOPS_MIN} ile ${TEMP_STOPS_MAX} arası renk durağı olmalı`;
  if (stops.some((s) => !Number.isFinite(s.tempC) || s.tempC < 0 || s.tempC > 120)) return "Sıcaklıklar 0 ile 120 °C arasında olmalı";
  if (stops.some((s, i) => i > 0 && s.tempC <= stops[i - 1].tempC)) return "Sıcaklıklar küçükten büyüğe ve birbirinden farklı olmalı";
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

export interface FanCurve {
  controlId: string;
  enabled: boolean;
  sourceSensorId: string;
  /** [temperature °C, fan %] pairs sorted by temperature. */
  points: [number, number][];
  hysteresisC: number;
}

// ---------- Settings ----------

export type PriorityClass = "idle" | "belowNormal" | "normal" | "aboveNormal" | "high" | "realtime";

export interface Settings {
  autoOptimize: boolean;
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
  /** Notify once per game session when the CPU stays throttled. */
  throttleAlert: boolean;
}

export interface UpdateInfo {
  version: string;
  current: string;
  url: string;
  notes: string;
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
