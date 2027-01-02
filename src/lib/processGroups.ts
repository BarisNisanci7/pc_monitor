import type { PriorityClass, ProcessInfo } from "./types";

/** All running processes of one program. */
export interface ProcessGroup {
  key: string;
  name: string;
  /** Null when it is hidden, or when different programs share the name. */
  exe: string | null;
  /** Busiest first. */
  procs: ProcessInfo[];
  cpu: number;
  memMb: number;
  /** Null = Windows gives no access to any of them. */
  priority: PriorityClass | "mixed" | null;
  affinity: string | "mixed" | null;
}

export type ProcessSort = "cpu" | "mem" | "name";

/** The value all of them share; `same` tells which spellings mean the same. */
function common<T extends string>(values: (T | null)[], same: (v: T) => string = (v) => v): T | "mixed" | null {
  const known = values.filter((v): v is T => v != null);
  if (!known.length) return null;
  return known.every((v) => same(v) === same(known[0])) ? known[0] : "mixed";
}

const bits = (mask: string) => mask.toLowerCase().replace(/^0x0*/, "");

export function groupProcesses(list: ProcessInfo[]): ProcessGroup[] {
  const byName = new Map<string, ProcessInfo[]>();
  for (const p of list) {
    const key = p.name.toLowerCase();
    const found = byName.get(key);
    if (found) found.push(p);
    else byName.set(key, [p]);
  }
  return [...byName].map(([key, procs]) => {
    const exe = common(procs.map((p) => p.exe), (e) => e.toLowerCase());
    return {
      key,
      name: procs[0].name,
      exe: exe === "mixed" ? null : exe,
      procs: [...procs].sort((a, b) => b.cpu - a.cpu || b.memMb - a.memMb),
      cpu: procs.reduce((n, p) => n + p.cpu, 0),
      memMb: procs.reduce((n, p) => n + p.memMb, 0),
      priority: common(procs.map((p) => p.priority)),
      affinity: common(procs.map((p) => p.affinity), bits),
    };
  });
}

/** Sorted for display; `query` is part of a name or of a process number. */
export function sortGroups(groups: ProcessGroup[], sort: ProcessSort, query = ""): ProcessGroup[] {
  const q = query.trim().toLowerCase();
  return groups
    .filter((g) => !q || g.key.includes(q) || g.procs.some((p) => String(p.pid).includes(q)))
    .sort((a, b) => (sort === "cpu" ? b.cpu - a.cpu : sort === "mem" ? b.memMb - a.memMb : 0) || a.name.localeCompare(b.name));
}

/** The rows as they stood in `before`, so that nothing moves under the mouse. */
export function keepOrder<G extends { key: string }>(groups: G[], before: string[]): G[] {
  const place = new Map(before.map((key, i) => [key, i]));
  const at = (g: G) => place.get(g.key) ?? before.length;
  return [...groups].sort((a, b) => at(a) - at(b));
}
