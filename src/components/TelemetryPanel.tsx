import { useEffect, useState, type ReactNode } from "react";
import {
  Activity, ArrowLeft, ArrowRight, Clock, Cpu, Fan, Gamepad2, Maximize2, MemoryStick, Minimize2, MonitorPlay, Network, Plus, RotateCcw, Thermometer, X, Zap,
} from "lucide-react";
import { api } from "../lib/api";
import { locale, t } from "../lib/i18n";
import { useBridge, useHardware, usePoll, useSettings, useTelemetry } from "../lib/store";
import { DASH, GPU_LOAD, fmt, fmtMb, fmtUnit, loadColor, pct, tail, tempColor } from "../lib/format";
import { stats } from "../lib/chartMath";
import { liveTime } from "../lib/chartTime";
import { busiestCore, coreBlocks } from "../lib/cores";
import { DEFAULT_LAYOUT, PANEL_PRESETS, PANEL_WIDGETS, packLayout } from "../lib/panelLayout";
import type { NetSnapshot, PanelLayout, PanelWidget, PanelWidgetId } from "../lib/types";
import { C_CPU, C_GPU, C_RAM, CoreChart, LabeledBar, Legend, LineChart, THROTTLE, ThrottleStrip, type Series, type ThrottleReason } from "./charts";
import { fmtRate, mbit } from "./NetworkCard";
import { Btn, Card, NoValue, Select, cx } from "./ui";

const WINDOW = 120;
const TIME = liveTime(WINDOW);

/** Average and highest of a line, for the middle of its time axis. */
function summary(s: Series, unit: string) {
  const { avg, max } = stats(s.data);
  return t("ort. {avg}, en yüksek {max}", { avg: fmtUnit(avg, 0, unit), max: fmtUnit(max, 0, unit) });
}

/** The lines of a chart with the value each of them has now. */
const nowItems = (series: Series[], unit: string) => series.map((s) => ({ color: s.color, dash: !!s.dash, label: s.label, value: fmtUnit(stats(s.data).last, 0, unit) }));

function Big({ label, value, unit, color, glow, small }: { label: string; value: string; unit?: string; color?: string; glow?: boolean; small?: boolean }) {
  return (
    <div className="min-w-0">
      <div className="truncate text-xs font-medium text-dim">{label}</div>
      <div className={cx("num truncate leading-none", glow && value !== DASH && "glow")} style={{ color, fontSize: small ? "clamp(1rem, 1.5vw, 1.9rem)" : "clamp(1.2rem, calc(3.6vw - 13px), 3rem)" }}>
        {value === DASH ? <NoValue /> : value}
        {unit && value !== DASH && <span className="ml-1 text-[0.4em] text-dim">{unit}</span>}
      </div>
    </div>
  );
}

function NetworkWidget() {
  const net = usePoll<NetSnapshot>(() => api.getNetwork(), 2000);
  const [hist, setHist] = useState<{ rx: (number | null)[]; tx: (number | null)[] }>({ rx: [], tx: [] });
  const d = net.data;
  useEffect(() => {
    if (!d) return;
    const up = d.adapters.filter((a) => a.connected);
    const sum = (k: "rxBps" | "txBps") => (up.some((a) => a[k] != null) ? up.reduce((s, a) => s + (a[k] ?? 0), 0) : null);
    setHist((h) => ({ rx: [...h.rx, mbit(sum("rxBps"))].slice(-60), tx: [...h.tx, mbit(sum("txBps"))].slice(-60) }));
  }, [d]);
  const up = d?.adapters.filter((a) => a.connected) ?? [];
  const sum = (k: "rxBps" | "txBps") => (up.some((a) => a[k] != null) ? up.reduce((s, a) => s + (a[k] ?? 0), 0) : null);
  return (
    <Card title={t("Ağ")} icon={<Network />} bodyClass="flex flex-col gap-2" right={<span className="truncate text-[11px] text-faint">{up.map((a) => a.name).join(", ") || t("Bağlantı yok")}</span>}>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(6.5rem,1fr))] gap-3">
        <Big small label={t("İndirme")} value={fmtRate(sum("rxBps"))} color={C_CPU} />
        <Big small label={t("Yükleme")} value={fmtRate(sum("txBps"))} color="var(--color-violet)" />
        <Big small label={t("Ping")} value={d?.pingHost ? (d.pingMs != null ? String(d.pingMs) : "—") : t("Kapalı")} unit={d?.pingMs != null ? "ms" : undefined} />
      </div>
      <LineChart
        className="min-h-8 flex-1"
        unit=" Mbit/s"
        digits={1}
        time={liveTime(120, 2)}
        series={[
          { label: t("İndirme"), data: tail(hist.rx, 60), color: C_CPU, fill: true },
          { label: t("Yükleme"), data: tail(hist.tx, 60), color: "var(--color-violet)" },
        ]}
      />
    </Card>
  );
}

function ClockWidget() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(t);
  }, []);
  return (
    <Card title={t("Saat")} icon={<Clock />} bodyClass="flex flex-col items-center justify-center gap-1">
      <div className="num glow leading-none text-accent" style={{ fontSize: "clamp(2rem, 4.5vw, 5.5rem)" }}>
        {now.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" })}
        <span className="ml-1 text-[0.35em] text-dim">{String(now.getSeconds()).padStart(2, "0")}</span>
      </div>
      <div className="text-sm text-dim">{now.toLocaleDateString(locale(), { weekday: "long", day: "numeric", month: "long" })}</div>
    </Card>
  );
}

/** Move / resize / remove buttons over a widget while the layout is being edited. */
function EditBar({ item, index, count, columns, onChange }: { item: PanelWidget; index: number; count: number; columns: number; onChange: (op: "left" | "right" | "remove" | "w+" | "w-" | "h+" | "h-") => void }) {
  const b = "inline-flex size-6 items-center justify-center rounded-md hover:bg-line disabled:opacity-30 [&>svg]:size-3.5";
  return (
    <div className="absolute inset-0 z-10 flex items-start justify-end rounded-2xl border-2 border-dashed border-accent/60 bg-bg/40 p-2">
      <div className="flex items-center gap-0.5 rounded-lg border border-line2 bg-panel px-1 py-0.5 text-xs shadow-pop">
        <button className={b} disabled={index === 0} onClick={() => onChange("left")} title={t("Öne al")}>
          <ArrowLeft />
        </button>
        <button className={b} disabled={index === count - 1} onClick={() => onChange("right")} title={t("Arkaya al")}>
          <ArrowRight />
        </button>
        <span className="mx-1 h-4 w-px bg-line2" />
        <button className={b} disabled={item.w <= 1} onClick={() => onChange("w-")} title={t("Daralt")}>
          −
        </button>
        <span className="num w-8 text-center text-dim">
          {Math.min(item.w, columns)}×{item.h}
        </span>
        <button className={b} disabled={item.w >= columns} onClick={() => onChange("w+")} title={t("Genişlet")}>
          +
        </button>
        <span className="mx-1 h-4 w-px bg-line2" />
        <button className={b} disabled={item.h <= 1} onClick={() => onChange("h-")} title={t("Kısalt")}>
          ↥
        </button>
        <button className={b} disabled={item.h >= 4} onClick={() => onChange("h+")} title={t("Uzat")}>
          ↧
        </button>
        <span className="mx-1 h-4 w-px bg-line2" />
        <button className={cx(b, "hover:text-hot")} disabled={count <= 1} onClick={() => onChange("remove")} title={t("Kaldır")}>
          <X />
        </button>
      </div>
    </div>
  );
}

/**
 * Live telemetry panel. `standalone` = second-monitor window (fills the viewport,
 * has its own title strip + fullscreen toggle). `editing` shows the layout controls.
 */
export function TelemetryPanel({ standalone, editing }: { standalone?: boolean; editing?: boolean }) {
  const samples = useTelemetry();
  const hw = useHardware();
  const [settings, update] = useSettings();
  const s = samples.length ? samples[samples.length - 1] : null;
  const win = tail(samples, WINDOW);
  const bridge = useBridge();
  const [fs, setFs] = useState(false);
  const layout: PanelLayout = settings?.panelLayout?.widgets?.length ? settings.panelLayout : DEFAULT_LAYOUT;
  const setLayout = (l: PanelLayout) => update({ panelLayout: l });

  const toggleFs = async () => {
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const w = getCurrentWindow();
      const cur = await w.isFullscreen();
      await w.setFullscreen(!cur);
      setFs(!cur);
    } catch {
      // outside Tauri: fall back to the browser fullscreen API
      try {
        if (document.fullscreenElement) await document.exitFullscreen();
        else await document.documentElement.requestFullscreen();
        setFs(!!document.fullscreenElement);
      } catch {
        /* ignore */
      }
    }
  };

  useEffect(() => {
    if (!standalone) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F11" || (e.key === "Escape" && fs)) {
        e.preventDefault();
        void toggleFs();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [standalone, fs]);

  const gpu = s?.gpu ?? null;
  const fps = s?.fps ?? null;
  // Throttle timeline: what held the CPU back, per sample of the window.
  const limitWin = win.map((x) => x?.limits ?? null);
  const hasLimits = limitWin.some((l) => l != null);
  const throttleShare = (r: ThrottleReason) => {
    const known = limitWin.filter((l) => l != null).length;
    return known ? Math.round((limitWin.filter((l) => l?.reason === r).length / known) * 100) : 0;
  };
  const throttleSummary = (Object.keys(THROTTLE) as ThrottleReason[])
    .map((r) => ({ r, p: throttleShare(r) }))
    .filter((x) => x.p > 0);
  const ramPct = s ? pct(s.mem.usedMb, s.mem.totalMb) : null;
  const vramPct = gpu ? pct(gpu.memUsedMb, gpu.memTotalMb) : null;
  const perCore = s?.cpu.perCore ?? [];
  const busiest = busiestCore(perCore);
  const cpuLoad: Series = { label: "CPU", data: win.map((x) => x?.cpu.usage), color: C_CPU, fill: true };
  const gpuLoad: Series = { label: "GPU", data: win.map((x) => x?.gpu?.usage), color: C_GPU, fill: true };
  const temps: Series[] = [
    { label: "CPU", data: win.map((x) => x?.cpu.tempC), color: C_CPU },
    { label: "GPU", data: win.map((x) => x?.gpu?.tempC), color: C_GPU },
    { label: "Hotspot", data: win.map((x) => x?.gpu?.hotspotC), color: C_GPU, width: 1.5, dash: "4 3" },
  ];
  const power: Series[] = [
    { label: "CPU", data: win.map((x) => x?.cpu.powerW), color: C_CPU, fill: true },
    { label: "GPU", data: win.map((x) => x?.gpu?.powerW), color: C_GPU, fill: true },
    ...(hasLimits ? [{ label: t("CPU limiti"), data: win.map((x) => x?.limits?.powerLimitW), color: "var(--color-dim)", width: 1.5, dash: "6 4" }] : []),
  ];

  const render = (id: PanelWidgetId): ReactNode => {
    switch (id) {
      case "fps":
        return (
          <Card title={t("Kare Hızı")} icon={<MonitorPlay />} bodyClass="flex flex-col gap-2" right={s?.game && <span className="flex items-center gap-1 text-[11px] text-accent"><Gamepad2 className="size-3" />{s.game.name}</span>}>
            {fps ? (
              <>
                <div className="flex items-end gap-5">
                  <div title={`${fps.process} (PID ${fps.pid})`}>
                    <div className="text-xs font-medium text-dim">FPS</div>
                    <div className="num glow leading-[0.9] text-accent" style={{ fontSize: "clamp(2.6rem, 6vw, 7rem)" }}>
                      {fps.fps.toFixed(0)}
                    </div>
                  </div>
                  <div className="flex flex-col gap-2 pb-1">
                    <Big label={t("%1 Low")} value={fmt(fps.low1)} color="var(--color-warn)" />
                    <Big label={t("Kare süresi")} value={fmt(fps.frametimeMs, 1)} unit="ms" />
                  </div>
                </div>
                <LineChart
                  className="min-h-8 flex-1"
                  time={TIME}
                  series={[
                    { label: "FPS", data: win.map((x) => x?.fps?.fps), color: "var(--color-accent)", fill: true },
                    { label: t("%1 Low"), data: win.map((x) => x?.fps?.low1), color: "var(--color-warn)", width: 1.5 },
                  ]}
                />
              </>
            ) : (
              <p className="m-auto max-w-64 text-center text-[13px] leading-relaxed text-dim">
                {bridge?.status === "running" && bridge.elevated ? t("Bir oyun çalışırken FPS burada görünür.") : t("FPS için sensör köprüsünün yönetici olarak çalışması gerekir.")}
              </p>
            )}
          </Card>
        );
      case "cpu":
        return (
          <Card title={t("İşlemci")} icon={<Cpu />} bodyClass="flex flex-col gap-2" right={<span className="num text-[11px] text-faint">{fmt(s?.cpu.freqMhz)} MHz</span>}>
            <div className="grid grid-cols-3 gap-2">
              <Big label={t("Kullanım")} value={fmt(s?.cpu.usage)} unit="%" color={loadColor(s?.cpu.usage)} glow />
              <Big label={t("Sıcaklık")} value={fmt(s?.cpu.tempC)} unit="°C" color={tempColor(s?.cpu.tempC)} />
              <Big label={t("Güç")} value={fmt(s?.cpu.powerW)} unit="W" />
            </div>
            <LineChart className="min-h-8 flex-1" max={100} unit="%" time={TIME} caption={summary(cpuLoad, "%")} series={[cpuLoad]} />
          </Card>
        );
      case "gpu":
        return (
          <Card title={t("Ekran Kartı")} icon={<Activity />} bodyClass="flex flex-col gap-2" right={<span className="truncate text-[11px] text-faint">{gpu?.name ?? t("GPU verisi yok")}</span>}>
            <div className="grid grid-cols-3 gap-2">
              <Big label={t("Kullanım")} value={fmt(gpu?.usage)} unit="%" color={GPU_LOAD} glow />
              <Big label={t("Sıcaklık")} value={fmt(gpu?.tempC)} unit="°C" color={tempColor(gpu?.tempC)} />
              <Big label={t("Güç")} value={fmt(gpu?.powerW)} unit="W" />
            </div>
            <LineChart className="min-h-8 flex-1" max={100} unit="%" time={TIME} caption={summary(gpuLoad, "%")} series={[gpuLoad]} />
          </Card>
        );
      case "memory":
        return (
          <Card title={t("Bellek")} icon={<MemoryStick />} bodyClass="flex flex-col justify-around gap-2">
            <LabeledBar label={`RAM ${fmtUnit(ramPct, 0, "%")}`} value={ramPct} color={ramPct != null && ramPct > 90 ? "var(--color-hot)" : C_RAM} text={s ? `${fmtMb(s.mem.usedMb)} / ${fmtMb(s.mem.totalMb)}` : "—"} />
            <LabeledBar label={`VRAM ${fmtUnit(vramPct, 0, "%")}`} value={vramPct} color={vramPct != null && vramPct > 90 ? "var(--color-hot)" : C_GPU} text={gpu?.memUsedMb != null ? `${fmtMb(gpu.memUsedMb)} / ${fmtMb(gpu.memTotalMb)}` : "—"} />
            <div className="grid grid-cols-3 gap-2 text-xs">
              <div><div className="text-xs font-medium text-dim">Hotspot</div><div className="num" style={{ color: tempColor(gpu?.hotspotC) }}>{fmt(gpu?.hotspotC, 0, "°C")}</div></div>
              <div><div className="text-xs font-medium text-dim">{t("GPU saat")}</div><div className="num">{fmt(gpu?.coreClockMhz, 0, " MHz")}</div></div>
              <div><div className="text-xs font-medium text-dim">{t("Bellek saat")}</div><div className="num">{fmt(gpu?.memClockMhz, 0, " MHz")}</div></div>
            </div>
          </Card>
        );
      case "temps":
        return (
          <Card title={t("Sıcaklıklar")} icon={<Thermometer />} bodyClass="flex flex-col gap-2">
            <Legend items={nowItems(temps, "°")} />
            <LineChart className="min-h-8 flex-1" min={20} max={100} unit="°C" time={TIME} series={temps} />
          </Card>
        );
      case "power":
        return (
          <Card
            title={t("Güç")}
            icon={<Zap />}
            bodyClass="flex flex-col gap-1.5"
            right={<Legend items={nowItems(power.slice(0, 2), " W")} />}
          >
            <LineChart
              className="min-h-8 flex-1"
              unit=" W"
              time={TIME}
              series={power}
              strip={hasLimits ? <ThrottleStrip className="h-2" reasons={limitWin.map((l) => l?.reason)} /> : undefined}
            />
            {hasLimits && (
              <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-dim">
                <span className="text-faint">{t("İşlemciyi sınırlayan")}</span>
                {throttleSummary.length ? (
                  throttleSummary.map(({ r, p }) => (
                    <span key={r} className="num flex items-center gap-1">
                      <span className="size-2 rounded-sm" style={{ background: THROTTLE[r].color }} />
                      {THROTTLE[r].label} {fmtUnit(p, 0, "%")}
                    </span>
                  ))
                ) : (
                  <span>{t("yok")}</span>
                )}
                <span className="ml-auto">
                  <Legend items={nowItems(power.slice(2), " W")} />
                </span>
              </div>
            )}
          </Card>
        );
      case "fans":
        return (
          <Card title={t("Fanlar")} icon={<Fan />} bodyClass="flex flex-col justify-center gap-1.5 overflow-auto">
            {s?.fans.length || gpu?.fanPct != null || gpu?.fanRpm != null ? (
              <>
                {(gpu?.fanPct != null || gpu?.fanRpm != null) && (
                  <div className="flex items-baseline justify-between gap-2 text-[13px]">
                    <span className="truncate text-dim">GPU fan</span>
                    <span className="num">{fmt(gpu?.fanRpm, 0, " RPM")} · {fmtUnit(gpu?.fanPct ?? null, 0, "%")}</span>
                  </div>
                )}
                {s?.fans.map((f) => (
                  <div key={f.id} className="flex items-baseline justify-between gap-2 text-[13px]">
                    <span className="truncate text-dim">{f.name}</span>
                    <span className="num shrink-0">{fmt(f.rpm, 0, " RPM")}{f.percent != null ? ` · ${fmtUnit(f.percent, 0, "%")}` : ""}</span>
                  </div>
                ))}
              </>
            ) : (
              <div className="text-center text-xs text-dim">{t("Fan verisi yok")}</div>
            )}
          </Card>
        );
      case "cores":
        return (
          <Card title={t("Çekirdek Yük Dağılımı")} icon={<Cpu />} bodyClass="flex flex-col" right={busiest && <span className="num truncate text-[11px] text-dim">{t("En yoğun: çekirdek {n}, {load}", { n: busiest.core, load: fmtUnit(busiest.load, 0, "%") })}</span>}>
            <CoreChart perCore={perCore} groups={coreBlocks(hw, perCore.length)} className="flex-1" />
          </Card>
        );
      case "network":
        return <NetworkWidget />;
      case "clock":
        return <ClockWidget />;
    }
  };

  const { placed, rows } = packLayout(layout);
  const hidden = PANEL_WIDGETS.filter((w) => !layout.widgets.some((x) => x.id === w.id));

  const edit = (index: number, op: "left" | "right" | "remove" | "w+" | "w-" | "h+" | "h-") => {
    const list = [...layout.widgets];
    const it = { ...list[index] };
    if (op === "left" || op === "right") {
      const j = op === "left" ? index - 1 : index + 1;
      [list[index], list[j]] = [list[j], list[index]];
    } else if (op === "remove") {
      list.splice(index, 1);
    } else {
      if (op === "w+") it.w = Math.min(layout.columns, it.w + 1);
      if (op === "w-") it.w = Math.max(1, Math.min(it.w, layout.columns) - 1);
      if (op === "h+") it.h = Math.min(4, it.h + 1);
      if (op === "h-") it.h = Math.max(1, it.h - 1);
      list[index] = it;
    }
    setLayout({ ...layout, widgets: list });
  };

  return (
    <div className={cx("flex min-h-0 flex-col", standalone ? "h-screen w-screen bg-bg p-4" : "h-full")}>
      {standalone && (
        <div data-tauri-drag-region className="mb-2 flex h-7 shrink-0 items-center gap-2 text-dim">
          <Activity className="size-3.5 text-accent" />
          <span data-tauri-drag-region className="text-xs font-semibold uppercase tracking-[0.2em]">
            {t("Telemetri")}
          </span>
          <span data-tauri-drag-region className="truncate text-xs text-faint">
            {hw ? `${hw.cpu.brand}${hw.gpus[0] ? " · " + hw.gpus[0].name : ""}` : ""}
          </span>
          <span className={cx("ml-auto size-1.5 rounded-full", s ? "pulse bg-accent" : "bg-faint")} />
          <button
            type="button"
            onClick={() => void toggleFs()}
            title={t("Tam ekran (F11)")}
            className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-lg border border-line2 px-2 text-xs hover:border-accent/60 hover:text-accent"
          >
            {fs ? <Minimize2 className="size-3.5" /> : <Maximize2 className="size-3.5" />}
            {fs ? t("Pencere") : t("Tam ekran")}
          </button>
        </div>
      )}

      {editing && settings && (
        <div className="mb-2 flex shrink-0 flex-wrap items-center gap-2 rounded-xl border border-accent/40 bg-accent/5 px-3 py-2 text-xs">
          <span className="font-medium text-accent">{t("Düzen")}</span>
          <span className="text-dim">{t("Sütun")}</span>
          <Select
            className="w-16"
            value={String(layout.columns)}
            onChange={(v) => setLayout({ ...layout, columns: Number(v) })}
            options={[1, 2, 3, 4, 5, 6].map((n) => ({ value: String(n), label: String(n) }))}
          />
          <span className="mx-1 h-4 w-px bg-line2" />
          <span className="text-dim">{t("Hazır")}</span>
          {PANEL_PRESETS.map((p) => (
            <Btn key={p.name} small onClick={() => setLayout(p.layout)}>
              {t(p.name)}
            </Btn>
          ))}
          {hidden.length > 0 && (
            <>
              <span className="mx-1 h-4 w-px bg-line2" />
              <span className="text-dim">{t("Ekle")}</span>
              {hidden.map((h) => (
                <Btn key={h.id} small variant="ghost" onClick={() => setLayout({ ...layout, widgets: [...layout.widgets, { id: h.id, w: 1, h: 1 }] })}>
                  <Plus /> {t(h.label)}
                </Btn>
              ))}
            </>
          )}
          <Btn small variant="ghost" className="ml-auto" onClick={() => setLayout(DEFAULT_LAYOUT)} title={t("Varsayılan düzene dön")}>
            <RotateCcw />
          </Btn>
        </div>
      )}

      <div
        className="grid min-h-0 flex-1 gap-2"
        style={{ gridTemplateColumns: `repeat(${layout.columns}, minmax(0,1fr))`, gridTemplateRows: `repeat(${rows}, minmax(0,1fr))` }}
      >
        {placed.map((p, i) => (
          <div key={p.id} className="relative grid min-h-0 min-w-0" style={{ gridColumn: `${p.col + 1} / span ${p.w}`, gridRow: `${p.row + 1} / span ${p.h}` }}>
            {render(p.id)}
            {editing && <EditBar item={layout.widgets[i]} index={i} count={placed.length} columns={layout.columns} onChange={(op) => edit(i, op)} />}
          </div>
        ))}
      </div>
    </div>
  );
}
