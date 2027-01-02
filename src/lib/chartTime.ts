/** Time axes for the charts, in words. */
import type { TimeAxis } from "../components/charts";
import { clockTicks, windowTicks } from "./chartMath";
import { locale, t } from "./i18n";

const ago = (s: number) => {
  if (s <= 0) return t("şimdi");
  if (s <= 90) return t("{n} sn önce", { n: s });
  return s % 60 ? t("{m} dk {s} sn önce", { m: Math.floor(s / 60), s: s % 60 }) : t("{n} dk önce", { n: s / 60 });
};

/** A window of `seconds` that ends now, one sample per `every` seconds. */
export function liveTime(seconds: number, every = 1): TimeAxis {
  const count = seconds <= 90 ? 4 : seconds / 60 + 1;
  return {
    ticks: windowTicks(seconds, count).map(({ at, ago: s }, i) => ({
      at,
      label: i === 0 || s === 0 ? ago(s) : seconds <= 90 ? t("{n} sn", { n: s }) : t("{n} dk", { n: Math.round(s / 60) }),
    })),
    name: (i, n) => ago((n - 1 - i) * every),
  };
}

const hm = (ms: number) => new Date(ms).toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });
const day = (ms: number) => new Date(ms).toLocaleDateString(locale(), { day: "numeric", month: "short" });

/** "14:05", or "2 Oca 14:05" on another day than `near`. */
export function momentText(ms: number, near = Date.now()): string {
  return new Date(ms).toDateString() === new Date(near).toDateString() ? hm(ms) : `${day(ms)} ${hm(ms)}`;
}

/** From one moment to another, without saying the same day twice. */
export function spanText(from: number, to: number): string {
  const a = momentText(from);
  return new Date(from).toDateString() === new Date(to).toDateString() ? `${a} – ${hm(to)}` : `${a} – ${day(to)} ${hm(to)}`;
}

/** Samples of `bucketS` seconds each, from `from` on (unix seconds). */
export function clockTime(from: number, to: number, bucketS: number): TimeAxis {
  return {
    ticks: clockTicks(from * 1000, to * 1000, 7).map((m) => ({ at: m.at, label: m.day ? day(m.t) : hm(m.t) })),
    name: (i) => {
      const a = (from + i * bucketS) * 1000;
      return bucketS < 120 ? momentText(a) : spanText(a, a + bucketS * 1000);
    },
  };
}

/** One sample per minute since the start of something. */
export function minuteTime(minutes: number): TimeAxis {
  const step = [1, 2, 5, 10, 15, 30, 60, 120].find((s) => minutes / s <= 7) ?? 240;
  const last = Math.max(1, minutes - 1);
  return {
    ticks: Array.from({ length: Math.floor(last / step) + 1 }, (_, i) => ({ at: (i * step) / last, label: t("{n} dk", { n: i * step }) })),
    name: (i) => t("{n}. dakika", { n: i + 1 }),
  };
}

/** One sample per second of a run that took `seconds`. */
export function runTime(seconds: number): TimeAxis {
  const step = [5, 10, 15, 30, 60, 120, 300, 600].find((s) => seconds / s <= 7) ?? 1200;
  const label = (s: number) => (s >= 60 && s % 60 === 0 ? t("{n} dk", { n: s / 60 }) : t("{n} sn", { n: Math.round(s) }));
  return {
    ticks: Array.from({ length: Math.floor(seconds / step) + 1 }, (_, i) => ({ at: (i * step) / seconds, label: label(i * step) })),
    name: (i, n) => t("{n}. saniye", { n: Math.round((i / Math.max(1, n - 1)) * seconds) }),
  };
}
