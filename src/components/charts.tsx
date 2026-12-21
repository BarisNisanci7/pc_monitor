import { useId, useRef } from "react";
import type { ReactNode } from "react";
import { cx } from "./ui";
import { t } from "../lib/i18n";
import { loadColor } from "../lib/format";

type Num = number | null | undefined;

export interface Series {
  data: Num[];
  color: string;
  fill?: boolean;
  width?: number;
  label?: string;
  /** SVG dash pattern, e.g. "4 3" for a limit line. */
  dash?: string;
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
    line += d;
    if (s.length > 1) area += `${d}L${s[s.length - 1][0].toFixed(2)} 100L${s[0][0].toFixed(2)} 100Z`;
  }
  return { line, area };
}

/**
 * Multi-series line/area chart. Fills its container (give the wrapper a height).
 * By default all series share one x-scale (longest series); `stretch` scales each
 * series over its own length (for overlaying runs of different lengths).
 */
export function LineChart({
  series,
  min = 0,
  max,
  className,
  grid = 4,
  stretch,
  unit = "",
  showScale = true,
}: {
  series: Series[];
  min?: number;
  max?: number;
  className?: string;
  grid?: number;
  stretch?: boolean;
  unit?: string;
  showScale?: boolean;
}) {
  let hi = max;
  if (hi === undefined) {
    let m = 0;
    for (const s of series) for (const v of s.data) if (v != null && Number.isFinite(v) && v > m) m = v;
    hi = m > 0 ? m * 1.1 : 1;
  }
  const n = Math.max(2, ...series.map((s) => s.data.length));
  const gid = useId();
  return (
    <div className={cx("relative min-h-0 w-full", className)}>
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" className="absolute inset-0 size-full overflow-visible">
        <defs>
          {series.map(
            (s, i) =>
              s.fill && (
                <linearGradient key={i} id={`${gid}-${i}`} x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0" style={{ stopColor: s.color, stopOpacity: 0.28 }} />
                  <stop offset="1" style={{ stopColor: s.color, stopOpacity: 0 }} />
                </linearGradient>
              ),
          )}
        </defs>
        {grid > 0 &&
          Array.from({ length: grid + 1 }, (_, i) => (
            <line
              key={i}
              x1="0"
              x2="100"
              y1={(i / grid) * 100}
              y2={(i / grid) * 100}
              stroke="var(--color-line)"
              strokeWidth="1"
              vectorEffect="non-scaling-stroke"
              strokeDasharray={i === grid ? undefined : "2 5"}
            />
          ))}
        {series.map((s, i) => {
          const p = buildPaths(s.data, stretch ? Math.max(2, s.data.length) : n, min, hi as number);
          return (
            <g key={i}>
              {s.fill && <path d={p.area} fill={`url(#${gid}-${i})`} />}
              <path
                d={p.line}
                fill="none"
                stroke={s.color}
                strokeWidth={s.width ?? 2}
                strokeLinejoin="round"
                strokeLinecap="round"
                strokeDasharray={s.dash}
                vectorEffect="non-scaling-stroke"
              />
            </g>
          );
        })}
      </svg>
      {showScale && (
        <>
          <span className="num pointer-events-none absolute right-1 top-0.5 rounded bg-panel/70 px-1 text-[10px] text-faint">
            {(hi as number).toFixed(hi! >= 10 ? 0 : 1)}
            {unit}
          </span>
          <span className="num pointer-events-none absolute bottom-0.5 right-1 rounded bg-panel/70 px-1 text-[10px] text-faint">
            {min}
            {unit}
          </span>
        </>
      )}
    </div>
  );
}

/** Tiny trend line without grid or scale (for tiles). */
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

export function Sparkline({ data, color, className, max }: { data: Num[]; color: string; className?: string; max?: number }) {
  return <LineChart className={className} grid={0} showScale={false} max={max} series={[{ data, color, fill: true, width: 1.5 }]} />;
}

export function Legend({ items }: { items: { color: string; label: ReactNode }[] }) {
  return (
    <div className="flex flex-wrap items-center justify-end gap-x-3.5 gap-y-0.5 text-xs text-dim">
      {items.map((it, i) => (
        <span key={i} className="inline-flex items-center gap-1.5">
          <span className="inline-block size-2 rounded-full" style={{ background: it.color }} />
          {it.label}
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

/** Per-logical-CPU vertical load bars. Fills its container height. */
export function CoreGrid({
  perCore,
  className,
  highlight,
  labels = true,
}: {
  perCore: number[];
  className?: string;
  /** optional per-core tint (e.g. group membership) */
  highlight?: (i: number) => string | undefined;
  labels?: boolean;
}) {
  if (!perCore.length) return <div className={cx("flex items-center justify-center text-xs text-dim", className)}>—</div>;
  return (
    <div className={cx("flex min-h-0 items-stretch gap-1", className)}>
      {perCore.map((v, i) => {
        const val = Math.min(100, Math.max(0, v || 0));
        const col = loadColor(val);
        return (
          <div key={i} className="flex min-w-0 flex-1 flex-col items-center gap-1" title={`CPU ${i}: ${val.toFixed(0)}%`}>
            <div className="relative min-h-6 w-full flex-1 overflow-hidden rounded-md bg-line/60">
              <div
                className="absolute inset-x-0 bottom-0 rounded-md"
                style={{
                  height: `${Math.max(val, 3)}%`,
                  background: `linear-gradient(to top, color-mix(in srgb, ${col} 55%, transparent), ${col})`,
                  transition: "height 0.4s ease",
                }}
              />
            </div>
            {labels && (
              <span className="num text-[10px] leading-none" style={{ color: highlight?.(i) ?? "var(--color-faint)" }}>
                {i}
              </span>
            )}
          </div>
        );
      })}
    </div>
  );
}

/** Frame-time plot (ms). Multiple runs are overlaid, each stretched over the full width. */
export function FrametimeChart({ runs, className }: { runs: { data: number[]; color: string }[]; className?: string }) {
  const all: number[] = [];
  for (const r of runs) for (const v of r.data) if (Number.isFinite(v)) all.push(v);
  if (!all.length) return <div className={cx("flex items-center justify-center text-xs text-dim", className)}>{t("Kare zamanı verisi yok")}</div>;
  all.sort((a, b) => a - b);
  // clip the scale at p99.5 * 1.3 so a single hitch does not flatten the plot
  const hi = Math.max(1, all[Math.min(all.length - 1, Math.floor(all.length * 0.995))] * 1.3);
  return <LineChart className={className} stretch unit=" ms" max={hi} series={runs.map((r) => ({ data: r.data, color: r.color, width: 1 }))} />;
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
            {p}%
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
