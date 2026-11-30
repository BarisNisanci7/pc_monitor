import type { FanPreset, PriorityClass } from "./types";

export const DASH = "—";

export function fmt(v: number | null | undefined, digits = 0, unit = ""): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return DASH;
  return v.toFixed(digits) + unit;
}

export function fmtMb(mb: number | null | undefined): string {
  if (mb === null || mb === undefined || !Number.isFinite(mb)) return DASH;
  return mb >= 1024 ? (mb / 1024).toFixed(1) + " GB" : mb.toFixed(0) + " MB";
}

export function fmtTime(ms: number | null | undefined): string {
  if (!ms) return DASH;
  const d = new Date(ms);
  return d.toLocaleString("tr-TR", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function fmtClock(ms: number): string {
  return new Date(ms).toLocaleTimeString("tr-TR");
}

export function pct(a: number | null | undefined, b: number | null | undefined): number | null {
  if (a == null || b == null || !b) return null;
  return (a / b) * 100;
}

/** CSS color for a temperature value. */
export function tempColor(t: number | null | undefined): string {
  if (t == null) return "var(--color-dim)";
  if (t >= 88) return "var(--color-hot)";
  if (t >= 75) return "var(--color-warn)";
  return "var(--color-accent)";
}

export function loadColor(v: number | null | undefined): string {
  if (v == null) return "var(--color-dim)";
  if (v >= 92) return "var(--color-hot)";
  if (v >= 75) return "var(--color-warn)";
  return "var(--color-accent)";
}

export const PRIORITIES: { value: PriorityClass; label: string }[] = [
  { value: "idle", label: "Boşta" },
  { value: "belowNormal", label: "Normalin Altı" },
  { value: "normal", label: "Normal" },
  { value: "aboveNormal", label: "Normalin Üstü" },
  { value: "high", label: "Yüksek" },
  { value: "realtime", label: "Gerçek Zamanlı" },
];

export function parseMask(mask: string | null | undefined): bigint {
  if (!mask) return 0n;
  try {
    return BigInt(mask.startsWith("0x") || mask.startsWith("0X") ? mask : "0x" + mask);
  } catch {
    return 0n;
  }
}

export function maskToHex(m: bigint): string {
  return "0x" + m.toString(16);
}

export function maskCount(mask: string | null | undefined): number {
  let m = parseMask(mask);
  let n = 0;
  while (m > 0n) {
    if (m & 1n) n++;
    m >>= 1n;
  }
  return n;
}

/** Last n items, left-padded with nulls so live charts keep a fixed time window. */
export function tail<T>(arr: T[], n: number): (T | null)[] {
  const out: (T | null)[] = arr.slice(-n);
  while (out.length < n) out.unshift(null);
  return out;
}

export function sensorUnit(kind: string): string {
  switch (kind) {
    case "Temperature":
      return "°C";
    case "Fan":
      return "RPM";
    case "Load":
    case "Control":
    case "Level":
    case "Humidity":
      return "%";
    case "Power":
      return "W";
    case "Voltage":
      return "V";
    case "Current":
      return "A";
    case "Clock":
      return "MHz";
    case "Frequency":
      return "Hz";
    case "Data":
      return "GB";
    case "SmallData":
      return "MB";
    case "Throughput":
      return "B/s";
    case "Energy":
      return "mWh";
    default:
      return "";
  }
}

export function sensorDigits(kind: string): number {
  switch (kind) {
    case "Voltage":
    case "Current":
      return 3;
    case "Fan":
    case "Clock":
    case "Throughput":
      return 0;
    default:
      return 1;
  }
}

export const FAN_PRESETS: { value: FanPreset; label: string; desc: string }[] = [
  { value: "auto", label: "Otomatik", desc: "Fan kontrolü üreticinin / EC'nin kendi eğrisinde; uygulama müdahale etmez." },
  { value: "silent", label: "Sessiz", desc: "Düşük devir, geç tepki; 88°C'de tam hız." },
  { value: "balanced", label: "Dengeli", desc: "Günlük kullanım ve oyun için orta yol; 85°C'de tam hız." },
  { value: "performance", label: "Performans", desc: "Erken ve agresif soğutma; 78°C'de tam hız." },
  { value: "max", label: "Maksimum", desc: "Tüm fanlar sabit %100." },
  { value: "custom", label: "Özel", desc: "Aşağıdaki fan başına eğri / manuel ayarlar geçerli." },
];

export function fanPresetLabel(p: string | null | undefined): string {
  return FAN_PRESETS.find((x) => x.value === p)?.label ?? DASH;
}
