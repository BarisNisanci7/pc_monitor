import type { BridgeStatus, CoolingHealth, DiskHealth, HardwareErrors, TelemetrySample } from "./types";

/** The most important thing to say about the computer right now. */
export type StatusId = "reading" | "ok" | "blind" | "noTemp" | "guard" | "cpuHot" | "gpuHot" | "throttle" | "disk" | "hardware" | "memory" | "vram" | "cooling";

export interface Status {
  id: StatusId;
  tone: "ok" | "info" | "warn" | "hot";
  value?: number;
  name?: string;
}

export interface StatusInput {
  /** Newest last; null = a second without a reading. */
  samples: (TelemetrySample | null | undefined)[];
  /** The temperatures the user is warned at; 0 = that warning is off. */
  cpuLimit: number;
  gpuLimit: number;
  bridge: { status: BridgeStatus; elevated: boolean } | null;
  /** The cooling guard is already showing a warning of its own. */
  guard: boolean;
  disks: Pick<DiskHealth, "model" | "verdict">[] | null;
  errors: HardwareErrors[] | null;
  cooling: Pick<CoolingHealth, "part" | "state" | "diffC">[] | null;
  now: number;
}

/** Seconds looked at, and how many of them must agree: a short peak is not a problem. */
const LOOK = 10;
const AGREE = 8;
const ENOUGH = 5;
const CPU_LIMIT = 95;
const GPU_LIMIT = 87;
const MEMORY_FULL = 0.92;
const VRAM_FULL = 0.95;
const RECENT_MS = 7 * 86_400_000;

export function statusOf(i: StatusInput): Status {
  const seen = i.samples.slice(-LOOK).filter((s) => s != null);
  const last = seen[seen.length - 1];
  const held = (test: (s: TelemetrySample) => boolean) => seen.length >= ENOUGH && seen.filter(test).length >= Math.min(AGREE, seen.length);

  if (i.guard) return { id: "guard", tone: "hot" };
  if (held((s) => (s.cpu.tempC ?? 0) >= (i.cpuLimit || CPU_LIMIT))) return { id: "cpuHot", tone: "hot", value: last.cpu.tempC ?? undefined };
  if (held((s) => (s.gpu?.tempC ?? 0) >= (i.gpuLimit || GPU_LIMIT))) return { id: "gpuHot", tone: "hot", value: last.gpu?.tempC ?? undefined };
  const bad = i.disks?.find((d) => d.verdict === "bad");
  if (bad) return { id: "disk", tone: "hot", name: bad.model };
  if (i.errors?.some((e) => e.fatal && i.now - e.last <= RECENT_MS)) return { id: "hardware", tone: "hot" };
  if (held((s) => s.limits?.reason === "thermal")) return { id: "throttle", tone: "warn" };
  if (held((s) => s.mem.usedMb >= s.mem.totalMb * MEMORY_FULL)) return { id: "memory", tone: "warn" };
  if (held((s) => s.gpu?.memUsedMb != null && !!s.gpu.memTotalMb && s.gpu.memUsedMb >= s.gpu.memTotalMb * VRAM_FULL)) return { id: "vram", tone: "warn" };
  const worn = i.disks?.find((d) => d.verdict === "warning");
  if (worn) return { id: "disk", tone: "warn", name: worn.model };
  const warmer = i.cooling?.find((c) => c.state === "warmer");
  if (warmer) return { id: "cooling", tone: "warn", value: warmer.diffC ?? undefined, name: warmer.part };

  if (seen.length < ENOUGH) return { id: "reading", tone: "info" };
  if (i.bridge?.status !== "running" || !i.bridge.elevated) return { id: "blind", tone: "info" };
  if (last.cpu.tempC == null) return { id: "noTemp", tone: "info" };
  return { id: "ok", tone: "ok" };
}
