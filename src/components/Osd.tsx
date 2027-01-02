import type { CSSProperties } from "react";
import { t } from "../lib/i18n";
import type { OverlayConfig, OverlayItemId, TelemetrySample } from "../lib/types";

type Kind = "temp" | "usage" | "fps" | "plain";
type Group = "FPS" | "GPU" | "CPU" | "RAM" | "SYS";

export interface OsdItemDef {
  id: OverlayItemId;
  group: Group;
  /** Short label shown in the overlay. */
  label: string;
  /** Turkish name + description for the settings page. */
  name: string;
  desc: string;
  unit: string;
  kind: Kind;
  digits: number;
  /** Numeric value (null = unavailable); `text` overrides the formatted number. */
  value: (s: TelemetrySample) => number | null;
  text?: (s: TelemetrySample) => string | null;
  /** History series for the sparkline; absent = no graph for this item. */
  series?: (s: TelemetrySample) => number | null;
}

const gb = (mb: number | null | undefined) => (mb == null ? null : mb / 1024);
const n = (v: number | null | undefined) => (v == null || !Number.isFinite(v) ? null : v);

export const OSD_ITEMS: OsdItemDef[] = [
  { id: "fps", group: "FPS", label: "FPS", name: "FPS", desc: t("Anlık kare hızı"), unit: "", kind: "fps", digits: 0, value: (s) => n(s.fps?.fps), series: (s) => n(s.fps?.fps) },
  { id: "low1", group: "FPS", label: t("%1"), name: t("%1 Low"), desc: t("Son ~10 saniyenin en yavaş %1 karesi"), unit: "", kind: "fps", digits: 0, value: (s) => (s.fps && s.fps.low1 > 0 ? s.fps.low1 : null) },
  { id: "frametime", group: "FPS", label: t("KARE"), name: t("Kare süresi"), desc: t("Ortalama kare süresi (ms)"), unit: "ms", kind: "plain", digits: 1, value: (s) => n(s.fps?.frametimeMs), series: (s) => n(s.fps?.frametimeMs) },
  { id: "gpuUsage", group: "GPU", label: t("YÜK"), name: t("GPU kullanımı"), desc: t("Ekran kartı yükü"), unit: "%", kind: "plain", digits: 0, value: (s) => n(s.gpu?.usage), series: (s) => n(s.gpu?.usage) },
  { id: "gpuTemp", group: "GPU", label: t("SIC"), name: t("GPU sıcaklığı"), desc: t("Ekran kartı çekirdek sıcaklığı"), unit: "°C", kind: "temp", digits: 0, value: (s) => n(s.gpu?.tempC), series: (s) => n(s.gpu?.tempC) },
  { id: "gpuHotspot", group: "GPU", label: "HOT", name: "GPU hotspot", desc: t("En sıcak nokta (sensör köprüsü gerekir)"), unit: "°C", kind: "temp", digits: 0, value: (s) => n(s.gpu?.hotspotC) },
  { id: "gpuPower", group: "GPU", label: t("GÜÇ"), name: t("GPU gücü"), desc: t("Ekran kartı güç tüketimi"), unit: "W", kind: "plain", digits: 0, value: (s) => n(s.gpu?.powerW), series: (s) => n(s.gpu?.powerW) },
  { id: "gpuClock", group: "GPU", label: t("SAAT"), name: t("GPU saat hızı"), desc: t("Çekirdek saat frekansı"), unit: "MHz", kind: "plain", digits: 0, value: (s) => n(s.gpu?.coreClockMhz) },
  {
    id: "vram", group: "GPU", label: "VRAM", name: "VRAM", desc: t("Kullanılan / toplam ekran belleği"), unit: "GB", kind: "plain", digits: 1,
    value: (s) => gb(s.gpu?.memUsedMb),
    text: (s) => (s.gpu?.memUsedMb == null ? null : s.gpu.memTotalMb ? `${(s.gpu.memUsedMb / 1024).toFixed(1)}/${(s.gpu.memTotalMb / 1024).toFixed(0)}` : (s.gpu.memUsedMb / 1024).toFixed(1)),
  },
  { id: "cpuUsage", group: "CPU", label: t("YÜK"), name: t("CPU kullanımı"), desc: t("İşlemci toplam yükü"), unit: "%", kind: "usage", digits: 0, value: (s) => n(s.cpu.usage), series: (s) => n(s.cpu.usage) },
  { id: "cpuTemp", group: "CPU", label: t("SIC"), name: t("CPU sıcaklığı"), desc: t("İşlemci sıcaklığı"), unit: "°C", kind: "temp", digits: 0, value: (s) => n(s.cpu.tempC), series: (s) => n(s.cpu.tempC) },
  { id: "cpuPower", group: "CPU", label: t("GÜÇ"), name: t("CPU gücü"), desc: t("İşlemci paket gücü (sensör köprüsü gerekir)"), unit: "W", kind: "plain", digits: 0, value: (s) => n(s.cpu.powerW), series: (s) => n(s.cpu.powerW) },
  { id: "cpuFreq", group: "CPU", label: t("SAAT"), name: t("CPU frekansı"), desc: t("İşlemci saat frekansı"), unit: "MHz", kind: "plain", digits: 0, value: (s) => (s.cpu.freqMhz > 0 ? s.cpu.freqMhz : null) },
  {
    id: "ram", group: "RAM", label: "RAM", name: "RAM", desc: t("Kullanılan / toplam bellek"), unit: "GB", kind: "plain", digits: 1,
    value: (s) => gb(s.mem.usedMb),
    text: (s) => `${(s.mem.usedMb / 1024).toFixed(1)}/${(s.mem.totalMb / 1024).toFixed(0)}`,
  },
  {
    id: "fan", group: "SYS", label: "FAN", name: "Fan", desc: t("İlk fanın devri (yoksa yüzdesi)"), unit: "", kind: "plain", digits: 0,
    value: (s) => n(s.fans[0]?.rpm ?? s.fans[0]?.percent ?? s.gpu?.fanRpm ?? s.gpu?.fanPct),
    text: (s) => {
      const f = s.fans[0];
      if (f?.rpm != null) return `${f.rpm.toFixed(0)} RPM`;
      if (f?.percent != null) return `${f.percent.toFixed(0)} %`;
      if (s.gpu?.fanRpm != null) return `${s.gpu.fanRpm.toFixed(0)} RPM`;
      if (s.gpu?.fanPct != null) return `${s.gpu.fanPct.toFixed(0)} %`;
      return null;
    },
  },
  {
    id: "clock", group: "SYS", label: t("SAAT"), name: t("Saat"), desc: t("Sistem saati (SS:DD)"), unit: "", kind: "plain", digits: 0,
    value: (s) => s.t,
    text: (s) => {
      const d = new Date(s.t);
      return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
    },
  },
  { id: "game", group: "SYS", label: t("OYUN"), name: t("Oyun adı"), desc: t("Algılanan oyunun adı"), unit: "", kind: "plain", digits: 0, value: (s) => (s.game ? 1 : null), text: (s) => s.game?.name ?? null },
];

export const OSD_ITEM_MAP: Record<string, OsdItemDef> = Object.fromEntries(OSD_ITEMS.map((i) => [i.id, i]));

const GROUP_COLOR: Record<Group, string> = { FPS: "#ffd54a", GPU: "#7dd957", CPU: "#5ab0ff", RAM: "#c58bff", SYS: "#9aa7b4" };
const AMBER = "#ffb53d";
const RED = "#ff5252";
// 1px outline + soft drop shadow keeps the text legible over any game frame.
const OUTLINE = "0 0 2px #000, 0 0 2px #000, 1px 1px 0 #000, -1px -1px 0 #000, 1px -1px 0 #000, -1px 1px 0 #000, 0 2px 6px rgba(0,0,0,.9)";

function tint(kind: Kind, v: number | null, base: string, on: boolean): string {
  if (!on || v == null) return base;
  if (kind === "temp") return v >= 88 ? RED : v >= 75 ? AMBER : base;
  if (kind === "usage") return v >= 90 ? AMBER : base;
  if (kind === "fps") return v < 30 ? RED : v < 50 ? AMBER : base;
  return base;
}

function Spark({ data, color }: { data: (number | null)[]; color: string }) {
  const pts = data.filter((v): v is number => v != null);
  if (pts.length < 2) return <span style={{ display: "inline-block", width: "4.2em", height: "1em" }} />;
  let lo = Math.min(...pts);
  let hi = Math.max(...pts);
  if (hi - lo < 1e-6) {
    hi += 1;
    lo -= 1;
  }
  const W = 60;
  const H = 14;
  const d = pts.map((v, i) => `${i ? "L" : "M"}${((i / (pts.length - 1)) * W).toFixed(1)} ${(H - 1 - ((v - lo) / (hi - lo)) * (H - 2)).toFixed(1)}`).join(" ");
  return (
    <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" style={{ width: "4.2em", height: "1em", display: "block", filter: "drop-shadow(0 0 1px #000) drop-shadow(0 1px 1px #000)" }}>
      <path d={d} fill="none" stroke={color} strokeWidth={1.4} strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}

export function Osd({
  config,
  sample,
  history,
  /** Per-item substitute values used only by the settings preview. */
  fallback,
}: {
  config: OverlayConfig;
  sample: TelemetrySample | null;
  history: TelemetrySample[];
  fallback?: Partial<Record<OverlayItemId, string>>;
}) {
  const rows = config.items.filter((i) => i.enabled && OSD_ITEM_MAP[i.id]).map((i) => ({ item: i, def: OSD_ITEM_MAP[i.id] }));
  if (!rows.length) return null;
  const scale = Math.min(2.5, Math.max(0.6, config.scale || 1));
  const color = /^#[0-9a-f]{6}$/i.test(config.color) ? config.color : "#22d3c5";
  const horizontal = config.layout === "horizontal";
  const recent = history.slice(-60);

  const root: CSSProperties = {
    fontSize: `${14 * scale}px`,
    fontFamily: '"Cascadia Mono", "JetBrains Mono", Consolas, ui-monospace, monospace',
    fontVariantNumeric: "tabular-nums",
    fontWeight: 600,
    lineHeight: 1.25,
    color: "#fff",
    textShadow: OUTLINE,
    background: config.bgOpacity > 0 ? `rgba(6,8,11,${Math.min(1, config.bgOpacity)})` : "transparent",
    borderRadius: "0.45em",
    padding: horizontal ? "0.3em 0.7em" : "0.45em 0.7em",
    width: "max-content",
    whiteSpace: "nowrap",
    pointerEvents: "none",
    userSelect: "none",
  };

  const cell = (def: OsdItemDef) => {
    const v = sample ? def.value(sample) : null;
    let text = v == null || !sample ? null : def.text ? def.text(sample) : v.toFixed(def.digits);
    let sampleMark = false;
    if (text == null && fallback?.[def.id] != null) {
      text = fallback[def.id]!;
      sampleMark = true;
    }
    const c = tint(def.kind, sampleMark ? null : v, color, config.colorByValue);
    return { text: text ?? "—", c, unit: text == null ? "" : def.unit, sampleMark };
  };

  if (horizontal) {
    return (
      <div style={{ ...root, display: "flex", alignItems: "center", gap: "0.7em" }}>
        {rows.map(({ item, def }, idx) => {
          const { text, c, unit, sampleMark } = cell(def);
          const newGroup = idx === 0 || rows[idx - 1].def.group !== def.group;
          return (
            <span key={item.id} style={{ display: "inline-flex", alignItems: "baseline", gap: "0.35em", borderLeft: idx ? "1px solid rgba(255,255,255,.22)" : undefined, paddingLeft: idx ? "0.7em" : 0 }}>
              {config.showLabels && (
                <span style={{ fontSize: "0.72em", color: GROUP_COLOR[def.group], letterSpacing: "0.04em" }}>
                  {newGroup && def.group !== "SYS" && def.group !== def.label ? `${def.group} ` : ""}
                  {def.label}
                </span>
              )}
              <span style={{ color: c }}>{text}</span>
              {unit && <span style={{ fontSize: "0.68em", opacity: 0.8 }}>{unit}</span>}
              {sampleMark && <span style={{ fontSize: "0.6em", opacity: 0.7 }}>{t("örnek")}</span>}
              {item.graph && def.series && <Spark data={recent.map((s) => def.series!(s))} color={c} />}
            </span>
          );
        })}
      </div>
    );
  }

  return (
    <div style={{ ...root, display: "grid", gridTemplateColumns: config.showLabels ? "auto auto 1fr auto" : "1fr auto", columnGap: "0.6em", rowGap: "0.08em", alignItems: "center" }}>
      {rows.map(({ item, def }, idx) => {
        const { text, c, unit, sampleMark } = cell(def);
        const newGroup = idx === 0 || rows[idx - 1].def.group !== def.group;
        return (
          <div key={item.id} style={{ display: "contents" }}>
            {config.showLabels && (
              <>
                <span style={{ fontSize: "0.72em", fontWeight: 700, color: GROUP_COLOR[def.group], letterSpacing: "0.05em", minWidth: "2.4em" }}>{newGroup && def.group !== "SYS" ? def.group : ""}</span>
                <span style={{ fontSize: "0.72em", opacity: 0.85, letterSpacing: "0.04em" }}>{def.group === def.label ? "" : def.label}</span>
              </>
            )}
            <span style={{ textAlign: "right", color: c, minWidth: "3.2em" }}>
              {text}
              {unit && <span style={{ fontSize: "0.68em", opacity: 0.8, marginLeft: "0.25em", color: "#fff" }}>{unit}</span>}
              {sampleMark && <span style={{ fontSize: "0.6em", opacity: 0.7, marginLeft: "0.3em", color: "#fff" }}>{t("örnek")}</span>}
            </span>
            <span>{item.graph && def.series ? <Spark data={recent.map((s) => def.series!(s))} color={c} /> : null}</span>
          </div>
        );
      })}
    </div>
  );
}
