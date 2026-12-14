import { useEffect, useState } from "react";
import { Activity, Cpu, Fan, Gamepad2, Maximize2, MemoryStick, Minimize2, MonitorPlay, Thermometer, Zap } from "lucide-react";
import { useHardware, useTelemetry } from "../lib/store";
import { fmt, fmtMb, loadColor, pct, tail, tempColor } from "../lib/format";
import { CoreGrid, LabeledBar, Legend, LineChart, THROTTLE, ThrottleStrip, type ThrottleReason } from "./charts";
import { Card, cx } from "./ui";

const WINDOW = 120;
const C_CPU = "var(--color-accent)";
const C_GPU = "var(--color-accent2)";
const C_HOT = "var(--color-warn)";

function Big({ label, value, unit, color, glow }: { label: string; value: string; unit?: string; color?: string; glow?: boolean }) {
  return (
    <div className="min-w-0">
      <div className="text-xs font-medium text-dim">{label}</div>
      <div className={cx("num leading-none", glow && "glow")} style={{ color, fontSize: "clamp(1.4rem, 2.6vw, 3rem)" }}>
        {value}
        {unit && <span className="ml-1 text-[0.4em] text-dim">{unit}</span>}
      </div>
    </div>
  );
}

/**
 * Live telemetry panel. `standalone` = second-monitor window (fills the viewport,
 * has its own title strip + fullscreen toggle).
 */
export function TelemetryPanel({ standalone }: { standalone?: boolean }) {
  const samples = useTelemetry();
  const hw = useHardware();
  const s = samples.length ? samples[samples.length - 1] : null;
  const win = tail(samples, WINDOW);
  const [fs, setFs] = useState(false);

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
  const groups = hw?.cpu.groups ?? [];
  const coreTint = (i: number) => {
    const g = groups.find((g) => g.kind !== "all" && g.logicalCpus.includes(i));
    if (!g) return undefined;
    return g.kind === "vcache" || g.kind === "performance" ? "var(--color-accent)" : "var(--color-dim)";
  };

  return (
    <div className={cx("flex min-h-0 flex-col", standalone ? "h-screen w-screen bg-bg p-4" : "h-full")}>
      {standalone && (
        <div data-tauri-drag-region className="mb-2 flex h-7 shrink-0 items-center gap-2 text-dim">
          <Activity className="size-3.5 text-accent" />
          <span data-tauri-drag-region className="text-xs font-semibold uppercase tracking-[0.2em]">
            Telemetri
          </span>
          <span data-tauri-drag-region className="truncate text-xs text-faint">
            {hw ? `${hw.cpu.brand}${hw.gpus[0] ? " · " + hw.gpus[0].name : ""}` : ""}
          </span>
          <span className={cx("ml-auto size-1.5 rounded-full", s ? "pulse bg-accent" : "bg-faint")} />
          <button
            type="button"
            onClick={() => void toggleFs()}
            title="Tam ekran (F11)"
            className="inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-lg border border-line2 px-2 text-xs hover:border-accent/60 hover:text-accent"
          >
            {fs ? <Minimize2 className="size-3.5" /> : <Maximize2 className="size-3.5" />}
            {fs ? "Pencere" : "Tam ekran"}
          </button>
        </div>
      )}

      <div
        className="grid min-h-0 flex-1 gap-2"
        style={{ gridTemplateColumns: "minmax(0,3fr) minmax(0,4fr) minmax(0,4fr)", gridTemplateRows: "minmax(0,5fr) minmax(0,4fr) minmax(0,3fr)" }}
      >
        {/* FPS */}
        <Card title="Kare Hızı" icon={<MonitorPlay />} bodyClass="flex flex-col gap-2" right={s?.game && <span className="flex items-center gap-1 text-[11px] text-accent"><Gamepad2 className="size-3" />{s.game.name}</span>}>
          <div className="flex items-end gap-5">
            <div>
              <div className="text-xs font-medium text-dim">FPS</div>
              <div className="num glow leading-[0.9] text-accent" style={{ fontSize: "clamp(2.6rem, 6vw, 7rem)" }}>
                {fps ? fps.fps.toFixed(0) : "—"}
              </div>
            </div>
            <div className="flex flex-col gap-2 pb-1">
              <Big label="%1 Low" value={fmt(fps?.low1)} color="var(--color-warn)" />
              <Big label="Kare süresi" value={fmt(fps?.frametimeMs, 1)} unit="ms" />
            </div>
          </div>
          <LineChart
            className="min-h-8 flex-1"
            series={[
              { data: win.map((x) => x?.fps?.fps), color: C_CPU, fill: true },
              { data: win.map((x) => x?.fps?.low1), color: C_HOT, width: 1 },
            ]}
          />
          <div className="truncate text-[11px] text-faint">{fps ? `${fps.process} (PID ${fps.pid})` : "FPS verisi için sensör köprüsü + çalışan bir oyun gerekir"}</div>
        </Card>

        {/* CPU */}
        <Card title="İşlemci" icon={<Cpu />} bodyClass="flex flex-col gap-2" right={<span className="num text-[11px] text-faint">{fmt(s?.cpu.freqMhz)} MHz</span>}>
          <div className="grid grid-cols-3 gap-4">
            <Big label="Kullanım" value={fmt(s?.cpu.usage)} unit="%" color={loadColor(s?.cpu.usage)} glow />
            <Big label="Sıcaklık" value={fmt(s?.cpu.tempC)} unit="°C" color={tempColor(s?.cpu.tempC)} />
            <Big label="Güç" value={fmt(s?.cpu.powerW)} unit="W" />
          </div>
          <LineChart className="min-h-8 flex-1" max={100} unit="%" series={[{ data: win.map((x) => x?.cpu.usage), color: C_CPU, fill: true }]} />
        </Card>

        {/* GPU */}
        <Card title="Ekran Kartı" icon={<Activity />} bodyClass="flex flex-col gap-2" right={<span className="truncate text-[11px] text-faint">{gpu?.name ?? "GPU verisi yok"}</span>}>
          <div className="grid grid-cols-3 gap-4">
            <Big label="Kullanım" value={fmt(gpu?.usage)} unit="%" color={gpu?.usage != null ? loadColor(gpu.usage) : undefined} glow />
            <Big label="Sıcaklık" value={fmt(gpu?.tempC)} unit="°C" color={tempColor(gpu?.tempC)} />
            <Big label="Güç" value={fmt(gpu?.powerW)} unit="W" />
          </div>
          <LineChart className="min-h-8 flex-1" max={100} unit="%" series={[{ data: win.map((x) => x?.gpu?.usage), color: C_GPU, fill: true }]} />
        </Card>

        {/* memory + clocks */}
        <Card title="Bellek" icon={<MemoryStick />} bodyClass="flex flex-col justify-around gap-2">
          <LabeledBar label="RAM" value={ramPct} text={s ? `${fmtMb(s.mem.usedMb)} / ${fmtMb(s.mem.totalMb)}` : "—"} />
          <LabeledBar label="VRAM" value={vramPct} color={vramPct != null && vramPct > 90 ? "var(--color-hot)" : C_GPU} text={gpu?.memUsedMb != null ? `${fmtMb(gpu.memUsedMb)} / ${fmtMb(gpu.memTotalMb)}` : "—"} />
          <div className="grid grid-cols-3 gap-2 text-xs">
            <div><div className="text-xs font-medium text-dim">Hotspot</div><div className="num" style={{ color: tempColor(gpu?.hotspotC) }}>{fmt(gpu?.hotspotC, 0, "°C")}</div></div>
            <div><div className="text-xs font-medium text-dim">GPU saat</div><div className="num">{fmt(gpu?.coreClockMhz, 0, " MHz")}</div></div>
            <div><div className="text-xs font-medium text-dim">Bellek saat</div><div className="num">{fmt(gpu?.memClockMhz, 0, " MHz")}</div></div>
          </div>
        </Card>

        {/* temps */}
        <Card title="Sıcaklıklar" icon={<Thermometer />} bodyClass="flex flex-col gap-1.5" right={<Legend items={[{ color: C_CPU, label: "CPU" }, { color: C_GPU, label: "GPU" }, { color: C_HOT, label: "Hotspot" }]} />}>
          <LineChart
            className="min-h-8 flex-1"
            min={20}
            max={105}
            unit="°"
            series={[
              { data: win.map((x) => x?.cpu.tempC), color: C_CPU },
              { data: win.map((x) => x?.gpu?.tempC), color: C_GPU },
              { data: win.map((x) => x?.gpu?.hotspotC), color: C_HOT, width: 1 },
            ]}
          />
        </Card>

        {/* power */}
        <Card
          title="Güç Tüketimi"
          icon={<Zap />}
          bodyClass="flex flex-col gap-1.5"
          right={
            <Legend
              items={[
                { color: C_CPU, label: "CPU W" },
                { color: C_GPU, label: "GPU W" },
                ...(hasLimits ? [{ color: "var(--color-dim)", label: "CPU limiti" }] : []),
              ]}
            />
          }
        >
          <LineChart
            className="min-h-8 flex-1"
            unit=" W"
            series={[
              { data: win.map((x) => x?.cpu.powerW), color: C_CPU, fill: true },
              { data: win.map((x) => x?.gpu?.powerW), color: C_GPU, fill: true },
              { data: win.map((x) => x?.limits?.powerLimitW), color: "var(--color-dim)", width: 1, dash: "4 3" },
            ]}
          />
          {hasLimits && (
            <div className="flex flex-col gap-1">
              <ThrottleStrip className="h-2" reasons={limitWin.map((l) => l?.reason)} />
              <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-dim">
                <span className="text-faint">İşlemciyi sınırlayan</span>
                {throttleSummary.length ? (
                  throttleSummary.map(({ r, p }) => (
                    <span key={r} className="num flex items-center gap-1">
                      <span className="size-2 rounded-sm" style={{ background: THROTTLE[r].color }} />
                      {THROTTLE[r].label} %{p}
                    </span>
                  ))
                ) : (
                  <span>yok</span>
                )}
                <span className="ml-auto text-faint">son {limitWin.length >= 60 ? `${Math.round(limitWin.length / 60)} dk` : `${limitWin.length} sn`}</span>
              </div>
            </div>
          )}
        </Card>

        {/* fans */}
        <Card title="Fanlar" icon={<Fan />} bodyClass="flex flex-col justify-center gap-1.5 overflow-auto">
          {s?.fans.length || gpu?.fanPct != null || gpu?.fanRpm != null ? (
            <>
              {(gpu?.fanPct != null || gpu?.fanRpm != null) && (
                <div className="flex items-baseline justify-between gap-2 text-[13px]">
                  <span className="truncate text-dim">GPU fan</span>
                  <span className="num">{fmt(gpu?.fanRpm, 0, " RPM")} · {fmt(gpu?.fanPct, 0, "%")}</span>
                </div>
              )}
              {s?.fans.map((f) => (
                <div key={f.id} className="flex items-baseline justify-between gap-2 text-[13px]">
                  <span className="truncate text-dim">{f.name}</span>
                  <span className="num shrink-0">{fmt(f.rpm, 0, " RPM")}{f.percent != null ? ` · ${f.percent.toFixed(0)}%` : ""}</span>
                </div>
              ))}
            </>
          ) : (
            <div className="text-center text-xs text-dim">Fan verisi yok</div>
          )}
        </Card>

        {/* per-core */}
        <Card title="Çekirdek Yük Dağılımı" icon={<Cpu />} className="col-span-2" bodyClass="flex flex-col" right={groups.filter((g) => g.kind !== "all").length > 0 && <Legend items={groups.filter((g) => g.kind !== "all").map((g) => ({ color: g.kind === "vcache" || g.kind === "performance" ? "var(--color-accent)" : "var(--color-dim)", label: g.label }))} />}>
          <CoreGrid perCore={s?.cpu.perCore ?? []} className="flex-1" highlight={coreTint} />
        </Card>
      </div>
    </div>
  );
}
