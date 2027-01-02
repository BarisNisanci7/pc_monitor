import { useId, useLayoutEffect, useRef, useState } from "react";
import type { KeyboardEvent, PointerEvent, ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "./ui";
import { t } from "../lib/i18n";
import { fmtUnit, loadColor } from "../lib/format";
import { atFraction, axis, stats } from "../lib/chartMath";
import type { Num } from "../lib/chartMath";

export const C_CPU = "var(--color-cpu)";
export const C_GPU = "var(--color-gpu)";
export const C_RAM = "var(--color-ram)";

export interface Series {
  data: Num[];
  color: string;
  fill?: boolean;
  width?: number;
  /** Names the line in the hover box; a line without one is left out of it. */
  label?: string;
  /** SVG dash pattern, e.g. "4 3" for a limit line. */
  dash?: string;
}

/** The bottom edge of a chart: marks along it (0..1) and the name of each moment. */
export interface TimeAxis {
  ticks: { at: number; label: string }[];
  name: (index: number, count: number) => string;
}

function buildPaths(data: Num[], n: number, min: number, max: number) {
  const span = max - min || 1;
  const segs: [number, number][][] = [];
  let cur: [number, number][] = [];
  const denom = Math.max(1, n - 1);
  data.forEach((v, i) => {
    if (v == null || !Number.isFinite(v)) {
      if (cur.length) segs.push(cur);
      cur = [];
      return;
    }
    const x = (i / denom) * 100;
    const y = 100 - ((Math.min(max, Math.max(min, v)) - min) / span) * 100;
    cur.push([x, y]);
  });
  if (cur.length) segs.push(cur);
  let line = "";
  let area = "";
  for (const s of segs) {
    const d = s.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(2)} ${y.toFixed(2)}`).join("");
    // A lone sample between two gaps is a dot, not nothing.
    line += s.length > 1 ? d : `${d}h0.01`;
    if (s.length > 1) area += `${d}L${s[s.length - 1][0].toFixed(2)} 100L${s[0][0].toFixed(2)} 100Z`;
  }
  return { line, area };
}

/** Size of an element, kept up to date. */
function useSize<E extends HTMLElement>() {
  const ref = useRef<E>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const read = () => setSize((s) => (s.w === el.clientWidth && s.h === el.clientHeight ? s : { w: el.clientWidth, h: el.clientHeight }));
    read();
    const o = new ResizeObserver(read);
    o.observe(el);
    return () => o.disconnect();
  }, []);
  return [ref, size] as const;
}

const digitsOf = (step: number) => (step >= 1 ? (step % 1 ? 1 : 0) : Math.min(3, Math.ceil(-Math.log10(step) - 1e-9)));
const axisWidth = (labels: string[]) => Math.max(...labels.map((l) => l.length)) * 6.3 + 9;

/** The marks of the value axis, written beside the plot. */
function ValueAxis({ labels, width }: { labels: string[]; width: number }) {
  return (
    <div aria-hidden className="relative shrink-0" style={{ width }}>
      {labels.map((l, i) => (
        <span key={i} className="num absolute right-2 -translate-y-1/2 whitespace-nowrap text-[11px] leading-none text-dim" style={{ top: `${100 - (i / (labels.length - 1)) * 100}%` }}>
          {l}
        </span>
      ))}
    </div>
  );
}

/** One hairline per axis mark. */
function GridLines({ count }: { count: number }) {
  return (
    <>
      {Array.from({ length: count }, (_, i) => (
        <span key={i} aria-hidden className={cx("absolute inset-x-0 h-px", i ? "bg-line" : "bg-line2")} style={{ bottom: `${(i / (count - 1)) * 100}%` }} />
      ))}
    </>
  );
}

/**
 * Multi-series line/area chart with a value axis, an optional time axis and the values under
 * the pointer (or under the arrow keys). Fills its container: give the wrapper a height.
 * By default all series share one x-scale (longest series); `stretch` scales each series over
 * its own length (for overlaying runs of different lengths). `bare` leaves only the lines.
 */
export function LineChart({
  series,
  min = 0,
  max,
  clip,
  className,
  stretch,
  unit = "",
  digits,
  bare,
  time,
  strip,
  caption,
  note,
  picked,
  onPick,
}: {
  series: Series[];
  min?: number;
  /** Top of the axis; data above it widens the axis unless `clip` is set. */
  max?: number;
  clip?: boolean;
  className?: string;
  stretch?: boolean;
  unit?: string;
  /** Decimals in the hover box. */
  digits?: number;
  bare?: boolean;
  time?: TimeAxis;
  /** Something on the same x-scale, right under the plot. */
  strip?: ReactNode;
  /** A line between the two ends of the time axis, in place of the marks there. */
  caption?: ReactNode;
  /** One more line in the hover box. */
  note?: (index: number, count: number) => ReactNode;
  /** A chosen moment, kept marked. */
  picked?: number | null;
  onPick?: (index: number) => void;
}) {
  const gid = useId();
  const [box, size] = useSize<HTMLDivElement>();
  const plot = useRef<HTMLDivElement>(null);
  const [hover, setHover] = useState<{ f: number; rect: DOMRect } | null>(null);

  const n = Math.max(1, ...series.map((s) => s.data.length));
  const timed = !!time && !bare && size.h >= 72;
  const room = Math.min(4, Math.max(1, Math.floor((size.h - (timed ? 22 : 0)) / 26)));
  const ax = axis(min, max, series.map((s) => s.data), room, clip);
  const labels = ax.ticks.map((v) => fmtUnit(v, digitsOf(ax.step), unit));
  const scaled = !bare && size.h >= 30;
  const left = scaled ? axisWidth(labels) : 0;
  const lo = bare ? min : ax.lo;
  const hi = bare ? (max ?? ax.hi) : ax.hi;
  const y = (v: number) => 100 - ((Math.min(hi, Math.max(lo, v)) - lo) / (hi - lo || 1)) * 100;

  const named = series.filter((s) => s.label);
  const live = !bare && named.length > 0 && n > 1;
  const index = hover && live ? atFraction(hover.f, n) : null;
  const place = index === null ? 0 : index / (n - 1);
  const valueAt = (s: Series) => s.data[stretch ? atFraction(place, s.data.length) : (index ?? 0)];

  const move = (e: PointerEvent) => {
    const rect = plot.current!.getBoundingClientRect();
    setHover({ f: (e.clientX - rect.left) / Math.max(1, rect.width), rect });
  };
  const keys = (e: KeyboardEvent) => {
    if ((e.key === "Enter" || e.key === " ") && onPick && index !== null) {
      e.preventDefault();
      onPick(index);
      return;
    }
    const step = { ArrowLeft: -1, ArrowRight: 1, PageUp: -10, PageDown: 10, Home: -n, End: n }[e.key];
    if (!step) return;
    e.preventDefault();
    const at = Math.min(n - 1, Math.max(0, (index ?? n - 1) + step));
    setHover({ f: at / (n - 1), rect: plot.current!.getBoundingClientRect() });
  };

  return (
    <div ref={box} className={cx("flex min-h-0 w-full flex-col", className)}>
      <div className={cx("flex min-h-0 flex-1", scaled && "pt-1.5")}>
        {scaled && <ValueAxis labels={labels} width={left} />}
        <div
          ref={plot}
          role={live ? "img" : undefined}
          aria-label={live ? named.map((s) => `${s.label} ${fmtUnit(stats(s.data).last, digits ?? 0, unit)}`).join(", ") : undefined}
          tabIndex={live && timed ? 0 : undefined}
          onPointerMove={live ? move : undefined}
          onPointerLeave={live ? () => setHover(null) : undefined}
          onKeyDown={live && timed ? keys : undefined}
          onBlur={live && timed ? () => setHover(null) : undefined}
          onClick={onPick && index !== null ? () => onPick(index) : undefined}
          className={cx("relative min-w-0 flex-1 rounded-sm", onPick && "cursor-pointer")}
        >
          {scaled && <GridLines count={labels.length} />}
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" className="absolute inset-0 size-full overflow-visible">
            <defs>
              {series.map(
                (s, i) =>
                  s.fill && (
                    <linearGradient key={i} id={`${gid}-${i}`} x1="0" y1="0" x2="0" y2="1">
                      <stop offset="0" style={{ stopColor: s.color, stopOpacity: 0.26 }} />
                      <stop offset="1" style={{ stopColor: s.color, stopOpacity: 0.02 }} />
                    </linearGradient>
                  ),
              )}
            </defs>
            {series.map((s, i) => {
              const p = buildPaths(s.data, stretch ? s.data.length : n, lo, hi);
              return (
                <g key={i}>
                  {s.fill && <path d={p.area} fill={`url(#${gid}-${i})`} />}
                  <path
                    d={p.line}
                    fill="none"
                    stroke={s.color}
                    strokeWidth={s.width ?? 2}
                    strokeLinejoin="round"
                    strokeLinecap={s.dash ? "butt" : "round"}
                    strokeDasharray={s.dash}
                    vectorEffect="non-scaling-stroke"
                  />
                </g>
              );
            })}
          </svg>
          {picked != null && n > 1 && <span aria-hidden className="absolute inset-y-0 w-px bg-accent" style={{ left: `${(picked / (n - 1)) * 100}%` }} />}
          {index !== null && (
            <>
              <span aria-hidden className="absolute inset-y-0 w-px bg-dim/70" style={{ left: `${place * 100}%` }} />
              {named.map((s, i) => {
                const v = valueAt(s);
                if (v == null || !Number.isFinite(v)) return null;
                return <span key={i} aria-hidden className="absolute size-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-panel" style={{ left: `${place * 100}%`, top: `${y(v)}%`, background: s.color }} />;
              })}
            </>
          )}
        </div>
      </div>
      {strip && (
        <div className="mt-1.5 shrink-0" style={{ marginLeft: left }}>
          {strip}
        </div>
      )}
      {timed && (
        <div aria-hidden className="num relative mt-2 h-3.5 shrink-0 text-[11px] leading-none text-dim" style={{ marginLeft: left }}>
          {time.ticks
            .filter((_, i) => caption == null || i === 0 || i === time.ticks.length - 1)
            .map((m, i) => (
              <span key={i} className={cx("absolute whitespace-nowrap", m.at > 0.97 ? "right-0" : m.at >= 0.03 && "-translate-x-1/2")} style={m.at > 0.97 ? undefined : { left: `${m.at * 100}%` }}>
                {m.label}
              </span>
            ))}
          {caption != null && <span className="absolute inset-x-0 mx-auto w-max max-w-[60%] truncate">{caption}</span>}
        </div>
      )}
      {index !== null &&
        hover &&
        createPortal(
          <div
            className="pointer-events-none fixed z-50 min-w-28 rounded-lg border border-line2 bg-panel2 px-3 py-2 text-xs shadow-pop"
            style={{
              left: hover.rect.left + place * hover.rect.width + (place > 0.5 ? -12 : 12),
              top: Math.min(hover.rect.top, window.innerHeight - 40 - 22 * (named.length + 2)),
              transform: place > 0.5 ? "translateX(-100%)" : undefined,
            }}
          >
            {time && <div className="num mb-1 whitespace-nowrap text-[11px] text-dim">{time.name(index, n)}</div>}
            {named.map((s, i) => (
              <div key={i} className="flex items-center gap-2 whitespace-nowrap leading-5">
                <LineKey color={s.color} dash={!!s.dash} />
                <span className="num min-w-9 font-semibold text-text">{fmtUnit(valueAt(s), digits ?? 0, unit)}</span>
                <span className="text-dim">{s.label}</span>
              </div>
            ))}
            {note?.(index, n)}
          </div>,
          document.body,
        )}
    </div>
  );
}

/** The short stroke that stands for a line beside its name. */
function LineKey({ color, dash }: { color: string; dash?: boolean }) {
  return <span aria-hidden className="inline-block h-0.5 w-3 shrink-0 rounded-full" style={{ background: dash ? `repeating-linear-gradient(to right, ${color} 0 4px, transparent 4px 6px)` : color }} />;
}

/** What each line says in numbers: now, on average and at its highest. */
export function Readout({ series, unit = "", digits = 0, peakOnly }: { series: Series[]; unit?: string; digits?: number; /** A past stretch has no "now": the average leads. */ peakOnly?: { avg: Num; max: Num }[] }) {
  return (
    <div className="flex flex-wrap gap-x-8 gap-y-2">
      {series.map((s, i) => {
        const st = peakOnly ? { last: null, ...peakOnly[i] } : stats(s.data);
        const big = peakOnly ? st.avg : st.last;
        return (
          <div key={s.label} className="min-w-28">
            <div className="flex items-center gap-2 text-xs text-dim">
              <LineKey color={s.color} dash={!!s.dash} />
              {s.label}
            </div>
            <div className="num mt-0.5 text-xl font-semibold leading-tight" style={{ fontFamily: "var(--font-display)" }}>
              {fmtUnit(big, digits, unit)}
            </div>
            <div className="num text-[11px] text-dim">
              {peakOnly ? t("ortalama, en yüksek {max}", { max: fmtUnit(st.max, digits, unit) }) : t("ort. {avg}, en yüksek {max}", { avg: fmtUnit(st.avg, digits, unit), max: fmtUnit(st.max, digits, unit) })}
            </div>
          </div>
        );
      })}
    </div>
  );
}

export type ThrottleReason = "thermal" | "power" | "current";

export const THROTTLE: Record<ThrottleReason, { color: string; label: string }> = {
  thermal: { color: "var(--color-hot)", label: t("Sıcaklık") },
  power: { color: "var(--color-warn)", label: t("Güç limiti") },
  current: { color: "var(--color-accent2)", label: t("Akım limiti") },
};

/**
 * One cell per sample, coloured by what held the CPU back (empty = nothing; a gap = no data).
 * Same x-scale as a LineChart over the same window.
 */
export function ThrottleStrip({ reasons, className }: { reasons: (ThrottleReason | null | undefined)[]; className?: string }) {
  return (
    <div className={cx("flex w-full overflow-hidden rounded-sm bg-line/40", className)}>
      {reasons.map((r, i) => (
        <div key={i} className="h-full min-w-0 flex-1" style={{ background: r ? THROTTLE[r].color : undefined, opacity: r ? 0.85 : 0 }} />
      ))}
    </div>
  );
}

/** Tiny trend line without axes (for tiles). */
export function Sparkline({ data, color, className, max }: { data: Num[]; color: string; className?: string; max?: number }) {
  return <LineChart className={className} bare max={max} series={[{ data, color, fill: true, width: 1.5 }]} />;
}

/** Names of the lines; with `value` also where each of them is now. */
export function Legend({ items }: { items: { color: string; label: ReactNode; value?: string; dash?: boolean }[] }) {
  return (
    <div className="flex flex-wrap items-center justify-end gap-x-3.5 gap-y-0.5 text-xs text-dim">
      {items.map((it, i) => (
        <span key={i} className="inline-flex items-center gap-1.5">
          <LineKey color={it.color} dash={it.dash} />
          {it.label}
          {it.value != null && <span className="num font-semibold text-text">{it.value}</span>}
        </span>
      ))}
    </div>
  );
}

export function RingGauge({
  value,
  label,
  sub,
  color,
  size = 96,
  text,
}: {
  value: Num;
  /** Caption under the ring; omit for a bare gauge. */
  label?: string;
  sub?: ReactNode;
  color?: string;
  size?: number;
  text?: string;
}) {
  const r = 41;
  const c = 2 * Math.PI * r;
  const arc = 0.75; // 270° sweep
  const v = value == null || !Number.isFinite(value) ? null : Math.min(100, Math.max(0, value));
  const col = color ?? loadColor(v);
  return (
    <div className="flex min-w-0 shrink-0 flex-col items-center gap-1">
      <div className="relative" style={{ width: size, height: size }}>
        <svg viewBox="0 0 100 100" className="size-full -rotate-[225deg]">
          <circle cx="50" cy="50" r={r} fill="none" stroke="var(--color-line)" strokeWidth="9" strokeDasharray={`${c * arc} ${c}`} strokeLinecap="round" />
          {v !== null && (
            <circle
              cx="50"
              cy="50"
              r={r}
              fill="none"
              stroke={col}
              strokeWidth="9"
              strokeDasharray={`${c * arc * (v / 100)} ${c}`}
              strokeLinecap="round"
              style={{ transition: "stroke-dasharray 0.5s ease, stroke 0.3s ease", filter: `drop-shadow(0 0 5px color-mix(in srgb, ${col} 55%, transparent))` }}
            />
          )}
        </svg>
        <div className="absolute inset-0 flex items-center justify-center">
          <span className="flex items-baseline">
            <span className="num font-semibold leading-none" style={{ fontSize: size * 0.27, fontFamily: "var(--font-display)", color: v === null ? "var(--color-dim)" : "var(--color-text)" }}>
              {text ?? (v === null ? "—" : v.toFixed(0))}
            </span>
            {!text && v !== null && <span className="ml-0.5 text-[11px] font-medium text-dim">%</span>}
          </span>
        </div>
      </div>
      {label && <div className="text-xs font-medium text-dim">{label}</div>}
      {sub && <div className="num -mt-0.5 text-[11px] text-faint">{sub}</div>}
    </div>
  );
}

export function Bar({ value, color, className }: { value: Num; color?: string; className?: string }) {
  const v = value == null || !Number.isFinite(value) ? 0 : Math.min(100, Math.max(0, value));
  return (
    <div className={cx("w-full overflow-hidden rounded-full bg-line", !/(^|\s)h-\d/.test(className ?? "") && "h-2", className)}>
      <div className="h-full rounded-full" style={{ width: `${v}%`, background: color ?? loadColor(value), transition: "width 0.4s ease" }} />
    </div>
  );
}

export function LabeledBar({ label, value, text, color }: { label: ReactNode; value: Num; text: ReactNode; color?: string }) {
  return (
    <div className="min-w-0">
      <div className="mb-1.5 flex items-baseline justify-between gap-2">
        <span className="truncate text-xs font-medium text-dim">{label}</span>
        <span className="num shrink-0 text-[13px]">{text}</span>
      </div>
      <Bar value={value} color={color} />
    </div>
  );
}

export interface CoreGroupBars {
  /** Empty when the processor has only one kind of core. */
  label: string;
  cpus: number[];
}

/** Load of every logical processor as a bar chart with a % axis, one block per group of cores. */
export function CoreChart({ perCore, groups, className }: { perCore: number[]; groups: CoreGroupBars[]; className?: string }) {
  const [box, size] = useSize<HTMLDivElement>();
  const load = (i: number) => Math.min(100, Math.max(0, perCore[i] || 0));
  const blocks = groups.map((g) => ({ ...g, cpus: g.cpus.filter((i) => i < perCore.length) })).filter((g) => g.cpus.length);
  const bars = blocks.reduce((n, g) => n + g.cpus.length, 0);
  if (!bars) return <div className={cx("flex items-center justify-center text-xs text-dim", className)}>—</div>;
  const marks = size.h >= 190 ? [0, 25, 50, 75, 100] : size.h >= 96 ? [0, 50, 100] : [0, 100];
  const labels = marks.map((v) => fmtUnit(v, 0, "%"));
  const left = axisWidth(labels);
  const slot = (size.w - left - 20 * (blocks.length - 1)) / bars;
  const numbers = slot >= 16;
  return (
    <div ref={box} className={cx("flex min-h-0 w-full", className)}>
      <div className="flex shrink-0 flex-col">
        {blocks.some((g) => g.label) && <div className="h-5 shrink-0" />}
        <div className="flex min-h-0 flex-1 pt-4">
          <ValueAxis labels={labels} width={left} />
        </div>
        <div className="h-4 shrink-0" />
      </div>
      <div className="flex min-w-0 flex-1 gap-5">
        {blocks.map((g, k) => (
          <div key={k} className="flex min-w-0 flex-col" style={{ flex: g.cpus.length }}>
            {blocks.some((b) => b.label) && (
              <div className="flex h-5 shrink-0 items-start gap-2 whitespace-nowrap text-xs leading-none text-dim">
                <span className="truncate pb-1">{g.label}</span>
                <span className="num shrink-0 text-text">{t("ort. {avg}", { avg: fmtUnit(g.cpus.reduce((n, i) => n + load(i), 0) / g.cpus.length, 0, "%") })}</span>
              </div>
            )}
            <div className="flex min-h-0 flex-1 pt-4">
              <div className="relative min-w-0 flex-1">
                <GridLines count={marks.length} />
                <div className="absolute inset-0 flex">
                  {g.cpus.map((i) => (
                    <div key={i} className="group relative min-w-0 flex-1" title={t("Çekirdek {n}: {load}", { n: i, load: fmtUnit(load(i), 0, "%") })}>
                      <div
                        className="absolute bottom-0 left-1/2 w-[68%] min-w-0.5 max-w-6 -translate-x-1/2 rounded-t group-hover:brightness-125"
                        style={{
                          height: `${load(i)}%`,
                          minHeight: 2,
                          background: `linear-gradient(to top, color-mix(in srgb, ${C_CPU} 45%, transparent), ${C_CPU})`,
                          transition: "height 0.4s ease",
                        }}
                      />
                      {numbers && (
                        <span className="num absolute inset-x-0 text-center text-[10px] leading-none text-text/85" style={{ bottom: `calc(${load(i)}% + 4px)`, transition: "bottom 0.4s ease" }}>
                          {load(i).toFixed(0)}
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              </div>
            </div>
            <div aria-hidden className="flex h-4 shrink-0 items-end">
              {g.cpus.map((i) => (
                <span key={i} className="num min-w-0 flex-1 text-center text-[10px] leading-none text-faint">
                  {numbers || i % 4 === 0 ? i : ""}
                </span>
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

/** Frame-time plot (ms). Multiple runs are overlaid, each stretched over the full width. */
export function FrametimeChart({ runs, className, time }: { runs: { data: number[]; color: string; label: string }[]; className?: string; time?: TimeAxis }) {
  const all: number[] = [];
  for (const r of runs) for (const v of r.data) if (Number.isFinite(v)) all.push(v);
  if (!all.length) return <div className={cx("flex items-center justify-center text-xs text-dim", className)}>{t("Kare zamanı verisi yok")}</div>;
  all.sort((a, b) => a - b);
  // clip the scale at p99.5 * 1.3 so a single hitch does not flatten the plot
  const hi = Math.max(1, all[Math.min(all.length - 1, Math.floor(all.length * 0.995))] * 1.3);
  return <LineChart className={className} stretch clip unit=" ms" digits={1} max={hi} time={time} series={runs.map((r) => ({ data: r.data, color: r.color, label: r.label, width: 1 }))} />;
}

/** Editable fan curve: drag points, double-click empty area to add, double-click a point to remove. */
export function CurveEditor({
  points,
  onChange,
  currentTemp,
}: {
  points: [number, number][];
  onChange: (p: [number, number][]) => void;
  currentTemp?: number | null;
}) {
  const ref = useRef<SVGSVGElement>(null);
  const drag = useRef<number | null>(null);
  const W = 320;
  const H = 170;
  const P = { l: 28, r: 8, t: 8, b: 20 };
  const T0 = 20;
  const T1 = 100;
  const sx = (t: number) => P.l + ((t - T0) / (T1 - T0)) * (W - P.l - P.r);
  const sy = (p: number) => P.t + (1 - p / 100) * (H - P.t - P.b);

  const toData = (e: { clientX: number; clientY: number }): [number, number] => {
    const rect = ref.current!.getBoundingClientRect();
    const x = ((e.clientX - rect.left) / rect.width) * W;
    const y = ((e.clientY - rect.top) / rect.height) * H;
    const t = T0 + ((x - P.l) / (W - P.l - P.r)) * (T1 - T0);
    const p = (1 - (y - P.t) / (H - P.t - P.b)) * 100;
    return [Math.round(Math.min(T1, Math.max(T0, t))), Math.round(Math.min(100, Math.max(0, p)))];
  };

  const move = (e: React.PointerEvent) => {
    const i = drag.current;
    if (i === null) return;
    const [t, p] = toData(e);
    const lo = i > 0 ? points[i - 1][0] + 1 : T0;
    const hi = i < points.length - 1 ? points[i + 1][0] - 1 : T1;
    const next = points.map((pt) => [pt[0], pt[1]] as [number, number]);
    next[i] = [Math.min(hi, Math.max(lo, t)), p];
    onChange(next);
  };

  const add = (e: React.MouseEvent) => {
    const [t, p] = toData(e);
    if (points.some((pt) => Math.abs(pt[0] - t) < 2)) return;
    onChange([...points, [t, p] as [number, number]].sort((a, b) => a[0] - b[0]));
  };

  const path = points.length
    ? `M${sx(T0)} ${sy(points[0][1])}` + points.map(([t, p]) => `L${sx(t)} ${sy(p)}`).join("") + `L${sx(T1)} ${sy(points[points.length - 1][1])}`
    : "";

  return (
    <svg
      ref={ref}
      viewBox={`0 0 ${W} ${H}`}
      className="w-full touch-none rounded-lg border border-line bg-bg/70"
      onPointerMove={move}
      onPointerUp={() => (drag.current = null)}
      onPointerLeave={() => (drag.current = null)}
      onDoubleClick={add}
    >
      {[0, 25, 50, 75, 100].map((p) => (
        <g key={p}>
          <line x1={P.l} x2={W - P.r} y1={sy(p)} y2={sy(p)} stroke="var(--color-line)" strokeDasharray="2 4" />
          <text x={P.l - 4} y={sy(p) + 3} textAnchor="end" fontSize="8" fill="var(--color-faint)" className="num">
            {fmtUnit(p, 0, "%")}
          </text>
        </g>
      ))}
      {[20, 40, 60, 80, 100].map((t) => (
        <g key={t}>
          <line x1={sx(t)} x2={sx(t)} y1={P.t} y2={H - P.b} stroke="var(--color-line)" strokeDasharray="2 4" />
          <text x={sx(t)} y={H - 6} textAnchor="middle" fontSize="8" fill="var(--color-faint)" className="num">
            {t}°
          </text>
        </g>
      ))}
      {currentTemp != null && currentTemp >= T0 && currentTemp <= T1 && (
        <line x1={sx(currentTemp)} x2={sx(currentTemp)} y1={P.t} y2={H - P.b} stroke="var(--color-warn)" strokeWidth="1" opacity="0.8" />
      )}
      {path && <path d={`${path}L${sx(T1)} ${sy(0)}L${sx(T0)} ${sy(0)}Z`} fill="var(--color-accent)" fillOpacity="0.08" />}
      {path && <path d={path} fill="none" stroke="var(--color-accent)" strokeWidth="2" strokeLinejoin="round" />}
      {points.map(([t, p], i) => (
        <circle
          key={i}
          cx={sx(t)}
          cy={sy(p)}
          r="5.5"
          fill="var(--color-accent)"
          stroke="var(--color-panel)"
          strokeWidth="2.5"
          className="cursor-grab"
          onPointerDown={(e) => {
            e.stopPropagation();
            drag.current = i;
            (e.target as Element).setPointerCapture?.(e.pointerId);
          }}
          onPointerUp={() => (drag.current = null)}
          onDoubleClick={(e) => {
            e.stopPropagation();
            if (points.length > 2) onChange(points.filter((_, j) => j !== i));
          }}
        />
      ))}
    </svg>
  );
}
