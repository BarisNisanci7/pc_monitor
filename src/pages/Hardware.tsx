import { Cpu, HardDrive, Info, Monitor, PackageCheck, Snowflake } from "lucide-react";
import { useHardware } from "../lib/store";
import { fmtMb, osText } from "../lib/format";
import { Bar } from "../components/charts";
import { BatteryCard, BatteryIcon, useBatteries } from "../components/BatteryCard";
import { CoolingCard, useCooling } from "../components/CoolingCard";
import { DiskHealthCard, VERDICT, useDiskHealth } from "../components/DiskHealthCard";
import { DriversCard, useFirmware } from "../components/DriversCard";
import { SystemHealthCard, healthIssues, useSystemHealth } from "../components/SystemHealthCard";
import { Group, InfoRow, Row } from "../components/SettingsRows";
import { Sections, useSection } from "../components/Sections";
import type { Section } from "../components/Sections";
import { Badge, Empty, PageHeader } from "../components/ui";
import type { CpuInfo, CpuTopologyKind, DiskInfo, HardwareProfile } from "../lib/types";
import { t, tb } from "../lib/i18n";

const TOPO: Record<CpuTopologyKind, string> = {
  dualCcdX3d: t("AMD X3D · Çift CCD (V-Cache + Frekans)"),
  multiCcd: t("Çoklu CCD"),
  hybrid: t("Hibrit (P-Core / E-Core)"),
  uniform: t("Tekdüze çekirdekler"),
};

type SectionId = "summary" | "cpu" | "display" | "disks" | "cooling" | "battery" | "drivers";

export default function Hardware() {
  const hw = useHardware();
  const [chosen, choose] = useSection<SectionId>("pcm.hardwareSection", "summary");
  // Read here, not in the sections: a warning must show in the list whichever section is open.
  const health = useSystemHealth();
  const disks = useDiskHealth();
  const cooling = useCooling();
  const batteries = useBatteries();
  const firmware = useFirmware();
  if (!hw)
    return (
      <div className="flex h-full flex-col">
        <PageHeader title={t("Donanım")} />
        <Empty>{t("Donanım bilgisi yükleniyor veya alınamadı.")}</Empty>
      </div>
    );

  const issues = healthIssues(health.data);
  const worst = (["bad", "warning"] as const).find((v) => disks.data?.some((d) => d.verdict === v));
  const sections: Section<SectionId>[] = [
    {
      id: "summary",
      label: t("Özet"),
      icon: <Info />,
      badge: issues > 0 && <Badge tone="warn">{t("{n} konu", { n: issues })}</Badge>,
      body: () => (
        <>
          <Computer hw={hw} />
          <SystemHealthCard health={health} />
        </>
      ),
    },
    { id: "cpu", label: t("İşlemci"), icon: <Cpu />, body: () => <Processor cpu={hw.cpu} /> },
    { id: "display", label: t("Ekran"), icon: <Monitor />, body: () => <Display hw={hw} /> },
    {
      id: "disks",
      label: t("Diskler"),
      icon: <HardDrive />,
      badge: worst && <Badge tone={VERDICT[worst].tone}>{VERDICT[worst].label}</Badge>,
      body: () => (
        <>
          <DiskSpace disks={hw.disks} />
          <DiskHealthCard disks={disks} />
        </>
      ),
    },
    {
      id: "cooling",
      label: t("Soğutma"),
      icon: <Snowflake />,
      badge: cooling.data?.some((h) => h.state === "warmer") && <Badge tone="warn">{t("Dikkat")}</Badge>,
      body: () => <CoolingCard cooling={cooling} />,
    },
    ...(batteries.length ? [{ id: "battery" as const, label: t("Pil"), icon: <BatteryIcon b={batteries[0]} />, body: () => <BatteryCard batteries={batteries} /> }] : []),
    { id: "drivers", label: t("Sürücüler ve BIOS"), icon: <PackageCheck />, body: () => <DriversCard firmware={firmware} /> },
  ];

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
      <Sections label={t("Donanım")} sections={sections} chosen={chosen} onChoose={choose} />
    </div>
  );
}

function Computer({ hw }: { hw: HardwareProfile }) {
  const model = `${hw.systemVendor} ${hw.systemModel}`.trim();
  const board = `${hw.boardVendor} ${hw.boardModel}`.trim();
  return (
    <Group title={t("Bilgisayar")}>
      <InfoRow label={t("İşlemci")}>{hw.cpu.brand}</InfoRow>
      <InfoRow label={t("Ekran kartı")}>{hw.gpus.map((g) => g.name).join(", ")}</InfoRow>
      <InfoRow label={t("Bellek")}>{fmtMb(hw.memoryTotalMb)}</InfoRow>
      {/* A self-built computer reports its motherboard as the model. */}
      {model !== board && <InfoRow label={t("Üretici / Model")}>{model}</InfoRow>}
      <InfoRow label={t("Anakart")}>{board}</InfoRow>
      <InfoRow label="BIOS">{hw.biosVersion}</InfoRow>
      <InfoRow label={t("İşletim sistemi")}>{osText(hw.osName, hw.osVersion)}</InfoRow>
      <InfoRow label={t("Bilgisayar adı")}>{hw.hostname}</InfoRow>
    </Group>
  );
}

function Processor({ cpu }: { cpu: CpuInfo }) {
  return (
    <>
      <Group title={t("İşlemci")}>
        <InfoRow label="Model">{cpu.brand}</InfoRow>
        <InfoRow label={t("Çekirdek / İş parçacığı")}>
          <span className="num">
            {cpu.physicalCores} / {cpu.logicalCores}
          </span>
        </InfoRow>
        <InfoRow label={t("Taban frekans")}>
          <span className="num">{cpu.baseMhz} MHz</span>
        </InfoRow>
        <InfoRow label={t("Yapı")}>{TOPO[cpu.topology] ?? cpu.topology}</InfoRow>
      </Group>
      <Group
        title={t("Çekirdek grupları")}
        note={cpu.gameMask && t("Oyunlar sayfasında çekirdek sabitleme açıkken oyun ve arka plan uygulamaları bu gruplara ayrılır.")}
      >
        {cpu.groups.map((g) => (
          <div key={g.id} className="flex flex-col gap-2.5 px-4 py-3.5">
            <div className="flex items-center gap-2 text-[13px]">
              <span>{tb(g.label)}</span>
              {g.mask === cpu.gameMask && <Badge tone="accent">{t("Oyun için")}</Badge>}
              {g.mask === cpu.backgroundMask && <Badge tone="blue">{t("Arka plan için")}</Badge>}
              <span className="num ml-auto text-xs text-dim">{t("{n} mantıksal çekirdek", { n: g.logicalCpus.length })}</span>
            </div>
            <div className="flex flex-wrap gap-1">
              {g.logicalCpus.map((i) => (
                <span key={i} className="num flex size-6 items-center justify-center rounded-md border border-line2 bg-panel2 text-[10px] text-dim">
                  {i}
                </span>
              ))}
            </div>
          </div>
        ))}
        {!cpu.groups.length && <Empty>{t("Çekirdek grubu algılanmadı")}</Empty>}
      </Group>
    </>
  );
}

function Display({ hw }: { hw: HardwareProfile }) {
  return (
    <>
      <Group title={t("Ekran Kartları")}>
        {hw.gpus.map((g, i) => (
          <Row key={i} label={<span className="font-medium">{g.name}</span>} hint={<span className="num">{t("Sürücü {driver}", { driver: g.driver ?? "—" })}</span>}>
            <span className="num text-[13px]">{g.vramMb ? `${fmtMb(g.vramMb)} VRAM` : "—"}</span>
          </Row>
        ))}
        {!hw.gpus.length && <Empty>{t("GPU algılanmadı")}</Empty>}
      </Group>
      <Group title={t("Monitörler")}>
        {hw.monitors.map((m, i) => (
          <Row
            key={i}
            label={
              <span className="flex items-center gap-2">
                <span className="font-medium">{m.name || t("Ekran {n}", { n: i + 1 })}</span>
                {m.primary && <Badge tone="accent">{t("Birincil")}</Badge>}
              </span>
            }
          >
            <span className="num text-[13px]">
              {m.width}×{m.height}, {m.refreshHz} Hz
            </span>
          </Row>
        ))}
        {!hw.monitors.length && <Empty>{t("Monitör algılanmadı")}</Empty>}
      </Group>
    </>
  );
}

function DiskSpace({ disks }: { disks: DiskInfo[] }) {
  return (
    <Group title={t("Doluluk")}>
      {disks.map((d, i) => {
        const used = d.totalGb - d.freeGb;
        return (
          <div key={i} className="px-4 py-3.5">
            <div className="mb-2 flex items-baseline gap-2 text-[13px]">
              <span className="num font-medium">{d.mount}</span>
              <span className="truncate text-dim">{d.name}</span>
              <Badge>{d.kind}</Badge>
              <span className="num ml-auto shrink-0 text-dim">
                {used.toFixed(0)} / {d.totalGb.toFixed(0)} GB
              </span>
            </div>
            <Bar value={d.totalGb ? (used / d.totalGb) * 100 : null} />
          </div>
        );
      })}
      {!disks.length && <Empty>{t("Disk bilgisi yok")}</Empty>}
    </Group>
  );
}
