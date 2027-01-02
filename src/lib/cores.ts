import type { HardwareProfile } from "./types";
import type { CoreGroupBars } from "../components/charts";
import { tb } from "./i18n";

/** The logical processors as the core chart draws them: a block per CCD or kind of core. */
export function coreBlocks(hw: HardwareProfile | null, count: number): CoreGroupBars[] {
  const groups = (hw?.cpu.groups ?? []).filter((g) => g.kind !== "all");
  if (groups.length > 1) return groups.map((g) => ({ label: tb(g.label), cpus: g.logicalCpus }));
  return [{ label: "", cpus: Array.from({ length: count }, (_, i) => i) }];
}

/** The logical processor with the most to do. */
export function busiestCore(perCore: number[]): { core: number; load: number } | null {
  if (!perCore.length) return null;
  const core = perCore.reduce((best, v, i) => (v > perCore[best] ? i : best), 0);
  return { core, load: perCore[core] };
}
