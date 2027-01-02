import type { ReactNode } from "react";
import { Cpu, Fan, Gamepad2, ListTree, MemoryStick, MonitorCog, Zap } from "lucide-react";
import { useBridge, useHardware, useSettings, useTelemetry } from "../lib/store";
import { GPU_LOAD, fanPresetLabel, fmt, fmtMb, fmtUnit, pct, tail, tempColor } from "../lib/format";
import { Bar, C_CPU, C_GPU, C_RAM, CoreChart, LineChart, RingGauge, Sparkline } from "../components/charts";
import { liveTime } from "../lib/chartTime";
import { Badge, Card, Empty, PageHeader, Stat } from "../components/ui";
import { QuickProfileCard } from "../components/QuickProfileCard";
import { NetworkCard } from "../components/NetworkCard";
import { LoadCard } from "../components/LoadCard";
import { busiestCore, coreBlocks } from "../lib/cores";
import { StatusLine } from "../components/StatusLine";
import type { StatusPage } from "../components/StatusLine";
import { t } from "../lib/i18n";

type Num = number | null | undefined;

/** One headline metric: ring gauge + the most useful secondary reading + a short trend. */
function MetricTile({
  icon,
  name,
  value,
  ring,
  primary,
  primaryColor,
  secondary,
  trend,
  trendColor,
}: {
  icon: ReactNode;
  name: string;
  value: Num;
  ring?: string;
  primary: ReactNode;
  primaryColor?: string;
  secondary: ReactNode;
  trend: Num[];
  trendColor: string;
}) {
  return (
    <Card className="col-span-6 xl:col-span-3" bodyClass="relative flex items-center gap-4 p-4 pb-6">
      <RingGauge value={value} color={ring} size={88} />
      <div className="relative z-10 min-w-0 flex-1">
        <div className="flex items-center gap-1.5 text-xs font-medium text-dim [&>svg]:size-3.5">
          {icon}
          {name}
        </div>
        <div className="num mt-1 truncate text-2xl font-semibold leading-tight" style={{ color: primaryColor, fontFamily: "var(--font-display)" }}>
          {primary}
        </div>
        <div className="num mt-0.5 truncate text-xs text-dim">{secondary}</div>
      </div>
      <Sparkline data={trend} color={trendColor} max={100} className="pointer-events-none !absolute inset-x-0 bottom-0 !h-7 opacity-45" />
    </Card>
  );
}

function FanRow({ name, rpm, percent }: { name: string; rpm: Num; percent: Num }) {
  return (
    <div>
      <div className="mb-1.5 flex justify-between gap-2 text-[13px]">
        <span className="truncate text-dim">{name}</span>
        <span className="num shrink-0">
          {fmt(rpm, 0, " RPM")}
          {percent != null ? <span className="text-dim"> · {fmtUnit(percent, 0, "%")}</span> : null}
        </span>
      </div>
      <Bar value={percent} color="var(--color-accent2)" />
    </div>
  );
}

export default function Dashboard({ onOpen }: { onOpen: (page: StatusPage) => void }) {
  const samples = useTelemetry();
  const hw = useHardware();
  const [settings] = useSettings();
  const bridge = useBridge();
  const s = samples.length ? samples[samples.length - 1] : null;
  const short = tail(samples, 40);
  const last90 = tail(samples, 90);
  const gpu = s?.gpu ?? null;
  const ramPct = s ? pct(s.mem.usedMb, s.mem.totalMb) : null;
  const vramPct = gpu ? pct(gpu.memUsedMb, gpu.memTotalMb) : null;
  const perCore = s?.cpu.perCore ?? [];
  const busiest = busiestCore(perCore);
  const hasGpuFan = gpu?.fanPct != null || gpu?.fanRpm != null;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Genel Bakış")}
        sub={hw ? `${hw.cpu.brand} · ${hw.gpus.map((g) => g.name).join(", ") || t("GPU yok")} · ${fmtMb(hw.memoryTotalMb)} RAM` : t("Donanım algılanıyor…")}
        right={
          s ? (
            <Badge tone="accent">
              <span className="pulse size-1.5 rounded-full bg-accent" />
              {t("Canlı")}
            </Badge>
          ) : (
            <Badge>{t("Veri bekleniyor")}</Badge>
          )
        }
      />
      <div className="-mr-2 grid min-h-0 flex-1 grid-cols-12 gap-4 overflow-auto pb-1 pr-2" style={{ gridAutoRows: "min-content" }}>
        <StatusLine className="col-span-12" onOpen={onOpen} />
        <QuickProfileCard className="col-span-12" />
        <MetricTile
          icon={<Cpu />}
          name={t("İşlemci")}
          value={s?.cpu.usage}
          primary={s?.cpu.tempC != null ? fmt(s.cpu.tempC, 0, "°C") : fmt(s?.cpu.usage, 0, "%")}
          primaryColor={s?.cpu.tempC != null ? tempColor(s.cpu.tempC) : undefined}
          secondary={[s?.cpu.freqMhz ? fmt(s.cpu.freqMhz, 0, " MHz") : null, s?.cpu.powerW != null ? fmt(s.cpu.powerW, 0, " W") : null].filter(Boolean).join(" · ") || "—"}
          trend={short.map((x) => x?.cpu.usage)}
          trendColor={C_CPU}
        />
        <MetricTile
          icon={<MonitorCog />}
          name={t("Ekran kartı")}
          value={gpu?.usage}
          ring={gpu?.usage != null ? GPU_LOAD : undefined}
          primary={gpu?.tempC != null ? fmt(gpu.tempC, 0, "°C") : fmt(gpu?.usage, 0, "%")}
          primaryColor={gpu?.tempC != null ? tempColor(gpu.tempC) : undefined}
          secondary={[gpu?.powerW != null ? fmt(gpu.powerW, 0, " W") : null, gpu?.hotspotC != null ? `Hotspot ${fmt(gpu.hotspotC, 0, "°")}` : gpu?.coreClockMhz != null ? fmt(gpu.coreClockMhz, 0, " MHz") : null].filter(Boolean).join(" · ") || "—"}
          trend={short.map((x) => x?.gpu?.usage)}
          trendColor={C_GPU}
        />
        <MetricTile
          icon={<MemoryStick />}
          name={t("Bellek")}
          value={ramPct}
          primary={s ? fmtMb(s.mem.usedMb) : "—"}
          secondary={s ? t("Toplam {total}", { total: fmtMb(s.mem.totalMb) }) : "—"}
          trend={short.map((x) => (x ? pct(x.mem.usedMb, x.mem.totalMb) : null))}
          trendColor={C_RAM}
        />
        <MetricTile
          icon={<MemoryStick />}
          name={t("Ekran belleği")}
          value={vramPct}
          primary={fmtMb(gpu?.memUsedMb)}
          secondary={gpu?.memTotalMb != null ? t("Toplam {total}", { total: fmtMb(gpu.memTotalMb) }) : "—"}
          trend={short.map((x) => (x?.gpu ? pct(x.gpu.memUsedMb, x.gpu.memTotalMb) : null))}
          trendColor={C_GPU}
        />

        <LoadCard className="col-span-12 xl:col-span-8" />

        <Card
          title={t("Oyun")}
          icon={<Gamepad2 />}
          className="col-span-12 xl:col-span-4"
          bodyClass="flex flex-col gap-3 p-4"
          right={s?.game ? <Badge tone="accent"><span className="pulse size-1.5 rounded-full bg-accent" />{t("Oynanıyor")}</Badge> : <Badge>{t("Boşta")}</Badge>}
        >
          {s?.game ? (
            <div className="flex items-baseline gap-2">
              <span className="truncate text-[15px] font-semibold">{s.game.name}</span>
              <span className="num ml-auto shrink-0 text-[11px] text-faint">PID {s.game.pid}</span>
            </div>
          ) : (
            <div className="m-auto max-w-64 text-center text-[13px] leading-relaxed text-dim">{t("Çalışan oyun algılanmadı. Bir oyun başlattığınızda burada görünür.")}</div>
          )}
          {s?.fps && (
            <div className="flex shrink-0 items-end gap-5">
              <div className="min-w-0">
                <div className="text-xs text-dim">FPS</div>
                <div className="num glow text-5xl font-semibold leading-none text-accent" style={{ fontFamily: "var(--font-display)" }}>
                  {fmt(s.fps.fps)}
                </div>
              </div>
              <div className="grid flex-1 grid-cols-2 gap-3 pb-0.5">
                <Stat label={t("%1 Low")} value={fmt(s.fps.low1)} color="var(--color-warn)" />
                <Stat label={t("Kare süresi")} value={fmt(s.fps.frametimeMs, 1)} unit="ms" />
              </div>
            </div>
          )}
          {s?.fps && (
            <LineChart
              className="min-h-24 flex-1"
              time={liveTime(90)}
              series={[
                { label: "FPS", data: last90.map((x) => x?.fps?.fps), color: "var(--color-accent)", fill: true },
                { label: t("%1 Low"), data: last90.map((x) => x?.fps?.low1), color: "var(--color-warn)", width: 1.5 },
              ]}
            />
          )}
          {bridge && !(bridge.status === "running" && bridge.elevated) && <div className="text-xs leading-snug text-faint">{t("FPS ölçümü için sensör köprüsünün yönetici olarak çalışması gerekir.")}</div>}
        </Card>

        <Card
          title={t("Çekirdek yükleri")}
          icon={<Cpu />}
          className="col-span-12"
          bodyClass="p-4 pb-3"
          right={busiest && <span className="num text-xs text-dim">{t("En yoğun: çekirdek {n}, {load}", { n: busiest.core, load: fmtUnit(busiest.load, 0, "%") })}</span>}
        >
          <CoreChart perCore={perCore} groups={coreBlocks(hw, perCore.length)} className="h-32" />
        </Card>

        <Card
          title={t("Fanlar")}
          icon={<Fan />}
          className="col-span-12"
          bodyClass="grid grid-cols-[repeat(auto-fit,minmax(13rem,1fr))] gap-x-8 gap-y-4 p-4"
          right={settings ? <Badge tone={settings.fanPreset === "auto" ? "dim" : "accent"}>{fanPresetLabel(settings.fanPreset)}</Badge> : undefined}
        >
          {hasGpuFan && <FanRow name="GPU fan" rpm={gpu?.fanRpm} percent={gpu?.fanPct} />}
          {s?.fans.map((f) => <FanRow key={f.id} name={f.name} rpm={f.rpm} percent={f.percent} />)}
          {!s?.fans.length && !hasGpuFan && <Empty>{bridge?.status === "running" ? t("Fan verisi yok") : t("Fan verisi için sensör köprüsü gerekir.")}</Empty>}
        </Card>

        <NetworkCard className="col-span-12" />

        <Card title={t("En çok kaynak kullananlar")} icon={<ListTree />} className="col-span-12" bodyClass="p-0">
          {s?.procs.length ? (
            <table className="w-full text-[13px]">
              <tbody>
                {s.procs.map((p) => (
                  <tr key={p.pid} className="border-b border-line/60 transition-colors last:border-0 hover:bg-panel2/50">
                    <td className="w-full max-w-0 truncate px-4 py-2.5">{p.name}</td>
                    <td className="num px-3 text-xs text-faint">{p.pid}</td>
                    <td className="w-40 px-3"><Bar value={p.cpu} /></td>
                    <td className="num w-16 px-3 text-right">{fmtUnit(p.cpu, 1, "%")}</td>
                    <td className="num w-24 px-4 text-right text-dim">{fmtMb(p.memMb)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <Empty>{t("İşlem verisi yok")}</Empty>
          )}
        </Card>
      </div>
    </div>
  );
}
