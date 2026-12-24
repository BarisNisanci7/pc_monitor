import type { ReactNode } from "react";
import { Cpu, HardDrive, Monitor, MonitorCog, Server } from "lucide-react";
import { useHardware } from "../lib/store";
import { fmtMb, maskCount } from "../lib/format";
import { Bar } from "../components/charts";
import { BatteryCard } from "../components/BatteryCard";
import { CoolingCard } from "../components/CoolingCard";
import { DiskHealthCard } from "../components/DiskHealthCard";
import { DriversCard } from "../components/DriversCard";
import { SystemHealthCard } from "../components/SystemHealthCard";
import { Badge, Card, Empty, PageHeader } from "../components/ui";
import type { CoreGroupKind, CpuTopologyKind } from "../lib/types";
import { t, tb } from "../lib/i18n";

const TOPO: Record<CpuTopologyKind, string> = {
  dualCcdX3d: t("AMD X3D · Çift CCD (V-Cache + Frekans)"),
  multiCcd: t("Çoklu CCD"),
  hybrid: t("Hibrit (P-Core / E-Core)"),
  uniform: t("Tekdüze çekirdekler"),
};

const GROUP: Record<CoreGroupKind, string> = {
  vcache: "V-Cache",
  frequency: t("Frekans"),
  performance: "P-Core",
  efficiency: "E-Core",
  all: t("Tümü"),
};

function Row({ k, v }: { k: string; v: ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-4 border-b border-line/60 py-2 text-[13px] last:border-0">
      <span className="shrink-0 text-dim">{k}</span>
      <span className="selectable min-w-0 truncate text-right">{v || "—"}</span>
    </div>
  );
}

export default function Hardware() {
  const hw = useHardware();
  if (!hw)
    return (
      <div className="flex h-full flex-col">
        <PageHeader title={t("Donanım")} />
        <Empty>{t("Donanım bilgisi yükleniyor veya alınamadı.")}</Empty>
      </div>
    );
  const { cpu } = hw;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Donanım")}
        sub={`${hw.systemVendor} ${hw.systemModel}`.trim() || hw.hostname}
        right={
          <>
            {hw.isLaptop && <Badge>{t("Dizüstü")}</Badge>}
            <Badge tone={hw.isAdmin ? "ok" : "dim"}>{hw.isAdmin ? t("Yönetici") : t("Standart kullanıcı")}</Badge>
          </>
        }
      />
      <div className="grid min-h-0 flex-1 auto-rows-max grid-cols-12 content-start gap-4 overflow-auto pr-1">
        <Card title={t("Sistem")} icon={<Server />} className="col-span-12 lg:col-span-5">
          <Row k={t("Bilgisayar adı")} v={hw.hostname} />
          <Row k={t("İşletim sistemi")} v={`${hw.osName} ${hw.osVersion}`} />
          <Row k={t("Üretici / Model")} v={`${hw.systemVendor} ${hw.systemModel}`} />
          <Row k={t("Anakart")} v={`${hw.boardVendor} ${hw.boardModel}`} />
          <Row k="BIOS" v={hw.biosVersion} />
          <Row k={t("Bellek")} v={fmtMb(hw.memoryTotalMb)} />
        </Card>

        <Card title={t("İşlemci")} icon={<Cpu />} className="col-span-12 lg:col-span-7" right={<Badge tone="accent">{TOPO[cpu.topology] ?? cpu.topology}</Badge>}>
          <Row k="Model" v={cpu.brand} />
          <Row k={t("Üretici")} v={cpu.vendor} />
          <Row k={t("Çekirdek / İş parçacığı")} v={<span className="num">{cpu.physicalCores} / {cpu.logicalCores}</span>} />
          <Row k={t("Taban frekans")} v={<span className="num">{cpu.baseMhz} MHz</span>} />
          <Row k={t("Oyun maskesi")} v={<span className="num">{cpu.gameMask ?? t("— (yönlendirme yok)")}</span>} />
          <Row k={t("Arka plan maskesi")} v={<span className="num">{cpu.backgroundMask ?? "—"}</span>} />
        </Card>

        <SystemHealthCard />

        <BatteryCard />

        <Card title={t("Çekirdek Topolojisi")} icon={<Cpu />} className="col-span-12" bodyClass="flex flex-col gap-4">
          {cpu.groups.length ? (
            cpu.groups.map((g) => (
              <div key={g.id} className="flex flex-wrap items-center gap-4">
                <div className="w-44 shrink-0">
                  <div className="flex items-center gap-2 text-[13px]">
                    <Badge tone={g.kind === "vcache" || g.kind === "performance" ? "accent" : g.kind === "all" ? "dim" : "blue"}>{GROUP[g.kind] ?? g.kind}</Badge>
                    <span className="truncate">{tb(g.label)}</span>
                  </div>
                  <div className="num mt-0.5 text-[11px] text-faint">
                    {g.mask} · {t("{count} mantıksal", { count: maskCount(g.mask) })}{g.l3Kb ? ` · L3 ${(g.l3Kb / 1024).toFixed(0)} MB` : ""}
                  </div>
                </div>
                <div className="flex flex-wrap gap-1">
                  {Array.from({ length: cpu.logicalCores }, (_, i) => {
                    const on = g.logicalCpus.includes(i);
                    return (
                      <span
                        key={i}
                        className={`num flex size-6 items-center justify-center rounded-md border text-[10px] ${on ? "border-accent/50 bg-accent/15 text-accent" : "border-line text-faint"}`}
                      >
                        {i}
                      </span>
                    );
                  })}
                </div>
              </div>
            ))
          ) : (
            <Empty>{t("Çekirdek grubu algılanmadı")}</Empty>
          )}
        </Card>

        <Card title={t("Ekran Kartları")} icon={<MonitorCog />} className="col-span-12 lg:col-span-6" bodyClass="flex flex-col gap-4">
          {hw.gpus.length ? (
            hw.gpus.map((g, i) => (
              <div key={i} className="border-b border-line/60 pb-2 last:border-0 last:pb-0">
                <div className="flex items-center gap-2">
                  <span className="truncate text-[13px] font-medium">{g.name}</span>
                  <Badge tone={g.vendor === "nvidia" ? "ok" : g.vendor === "amd" ? "hot" : g.vendor === "intel" ? "blue" : "dim"}>{g.vendor}</Badge>
                  {g.nvml && <Badge tone="accent">NVML</Badge>}
                </div>
                <div className="num mt-1 text-xs text-dim">{t("VRAM {vram} · Sürücü {driver}", { vram: fmtMb(g.vramMb), driver: g.driver ?? "—" })}</div>
              </div>
            ))
          ) : (
            <Empty>{t("GPU algılanmadı")}</Empty>
          )}
        </Card>

        <Card title={t("Monitörler")} icon={<Monitor />} className="col-span-12 lg:col-span-6" bodyClass="flex flex-col gap-2">
          {hw.monitors.length ? (
            hw.monitors.map((m, i) => (
              <div key={i} className="flex items-center gap-2 text-[13px]">
                <span className="truncate">{m.name || t("Ekran {n}", { n: i + 1 })}</span>
                {m.primary && <Badge tone="accent">{t("Birincil")}</Badge>}
                <span className="num ml-auto shrink-0 text-dim">{m.width}×{m.height} @ {m.refreshHz} Hz</span>
              </div>
            ))
          ) : (
            <Empty>{t("Monitör algılanmadı")}</Empty>
          )}
        </Card>

        <CoolingCard />

        <DiskHealthCard />

        <Card title={t("Diskler")} icon={<HardDrive />} className="col-span-12" bodyClass="grid grid-cols-1 gap-4 md:grid-cols-2">
          {hw.disks.length ? (
            hw.disks.map((d, i) => {
              const used = d.totalGb - d.freeGb;
              const p = d.totalGb ? (used / d.totalGb) * 100 : null;
              return (
                <div key={i}>
                  <div className="mb-1 flex items-baseline gap-2 text-[13px]">
                    <span className="num font-medium">{d.mount}</span>
                    <span className="truncate text-dim">{d.name}</span>
                    <Badge>{d.kind}</Badge>
                    <span className="num ml-auto shrink-0 text-dim">{used.toFixed(0)} / {d.totalGb.toFixed(0)} GB</span>
                  </div>
                  <Bar value={p} />
                </div>
              );
            })
          ) : (
            <Empty>{t("Disk bilgisi yok")}</Empty>
          )}
        </Card>

        <DriversCard />
      </div>
    </div>
  );
}
