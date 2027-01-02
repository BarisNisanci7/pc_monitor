/** The arithmetic behind the charts: round axis steps, time marks and the numbers beside a line. */

export type Num = number | null | undefined;

const known = (v: Num): v is number => v != null && Number.isFinite(v);

export interface Axis {
  lo: number;
  hi: number;
  step: number;
  ticks: number[];
}

/**
 * Round marks from `min` to `max`, cut in at most `room` steps. Without a `max`, or with data
 * above it, the axis grows with the data; `clip` keeps it where it is.
 */
export function axis(min: number, max: number | undefined, data: Num[][], room: number, clip = false): Axis {
  let top = max ?? min;
  if (!clip || max === undefined) for (const d of data) for (const v of d) if (known(v) && v > top) top = v;
  if (top <= min) top = min + 1;
  const raw = (top - min) / Math.max(1, room);
  const unit = 10 ** Math.floor(Math.log10(raw) + 1e-9);
  const step = ([1, 2, 2.5, 5, 10].find((k) => k * unit >= raw * (1 - 1e-6)) ?? 10) * unit;
  const from = Math.floor(min / step + 1e-6);
  const to = Math.ceil(top / step - 1e-6);
  const at = (i: number) => Number((i * step).toPrecision(10));
  return { lo: at(from), hi: at(to), step: at(1), ticks: Array.from({ length: to - from + 1 }, (_, i) => at(from + i)) };
}

/** What a line says in numbers: where it is now, its average and its highest point. */
export function stats(data: Num[]): { last: number | null; avg: number | null; max: number | null } {
  const v = data.filter(known);
  const last = data[data.length - 1];
  return {
    last: known(last) ? last : null,
    avg: v.length ? v.reduce((a, b) => a + b, 0) / v.length : null,
    max: v.length ? v.reduce((a, b) => Math.max(a, b)) : null,
  };
}

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;
const STEPS = [MIN, 2 * MIN, 5 * MIN, 10 * MIN, 15 * MIN, 30 * MIN, HOUR, 2 * HOUR, 3 * HOUR, 4 * HOUR, 6 * HOUR, 12 * HOUR, DAY, 2 * DAY, 5 * DAY, 10 * DAY, 30 * DAY];

export interface ClockTick {
  /** Place along the plot, 0..1. */
  at: number;
  t: number;
  /** A local midnight: shown as a date rather than 00:00. */
  day: boolean;
}

/** At most `most` marks on round local times between two moments (unix ms). */
export function clockTicks(from: number, to: number, most: number): ClockTick[] {
  const local = (t: number) => t - new Date(t).getTimezoneOffset() * MIN;
  const shift = local(from) - from;
  const marks = (step: number): ClockTick[] => {
    const out: ClockTick[] = [];
    for (let l = Math.ceil((from + shift) / step) * step; l - shift <= to; l += step) {
      // Daylight saving may have moved the clock since `from`.
      const t = l - (local(l - shift) - (l - shift));
      if (t >= from && t <= to) out.push({ at: (t - from) / (to - from), t, day: l % DAY === 0 });
    }
    return out;
  };
  for (const step of STEPS) {
    if ((to - from) / step - 1 > most) continue;
    const out = marks(step);
    if (out.length <= most) return out;
  }
  return [];
}

/** Marks for a window that ends now: `count` of them, from its start to 0 seconds ago. */
export function windowTicks(seconds: number, count: number): { at: number; ago: number }[] {
  return Array.from({ length: count }, (_, i) => ({ at: i / (count - 1), ago: Math.round(seconds * (1 - i / (count - 1))) }));
}

/** Index of the sample at a place (0..1) along a line of `n` samples. */
export function atFraction(f: number, n: number): number {
  return Math.min(n - 1, Math.max(0, Math.round(f * (n - 1))));
}
