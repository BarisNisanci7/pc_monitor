import { HeartPulse } from "lucide-react";
import { api } from "../lib/api";
import { usePoll } from "../lib/store";
import { DASH, tempColor } from "../lib/format";
import { locale, t, tb } from "../lib/i18n";
import type { DiskHealth } from "../lib/types";
import { Bar } from "./charts";
import { Badge, Card, Empty, Stat } from "./ui";

const VERDICT: Record<DiskHealth["verdict"], { label: string; tone: "ok" | "warn" | "hot" | "dim" }> = {
  good: { label: t("Sağlıklı"), tone: "ok" },
  warning: { label: t("Dikkat"), tone: "warn" },
  bad: { label: t("Sorunlu"), tone: "hot" },
  unknown: { label: t("Bilinmiyor"), tone: "dim" },
};

const fmtSize = (gb: number) => (gb >= 1000 ? (gb / 1000).toFixed(1) + " TB" : gb.toFixed(0) + " GB");

function lifeColor(left: number): string {
  if (left <= 10) return "var(--color-hot)";
  if (left <= 30) return "var(--color-warn)";
  return "var(--color-accent)";
}

function Drive({ d }: { d: DiskHealth }) {
  const v = VERDICT[d.verdict] ?? VERDICT.unknown;
  const n = d.nvme;
  const left = n ? Math.max(0, 100 - n.percentageUsed) : null;
  return (
    <div className="border-b border-line/60 pb-4 last:border-0 last:pb-0">
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <span className="truncate text-[13px] font-medium">{d.model}</span>
        <Badge>{d.bus}</Badge>
        <Badge tone={v.tone}>{v.label}</Badge>
        <span className="num ml-auto text-[11px] text-faint">{t("Sürücü {index} · Yazılım {firmware}", { index: d.index, firmware: d.firmware || DASH })}</span>
      </div>
      {n ? (
        <>
          <div className="grid grid-cols-2 gap-x-6 gap-y-4 md:grid-cols-4">
            <div className="min-w-0">
              <Stat label={t("Kalan ömür (tahmini)")} value={left} unit="%" color={lifeColor(left ?? 100)} />
              <Bar value={left} color={lifeColor(left ?? 100)} className="mt-2" />
            </div>
            <Stat label={t("Sıcaklık")} value={n.tempC == null ? DASH : n.tempC.toFixed(0)} unit={n.tempC == null ? undefined : "°C"} color={tempColor(n.tempC)} />
            <Stat label={t("Yazılan veri")} value={fmtSize(n.dataWrittenGb)} />
            <Stat label={t("Çalışma süresi")} value={n.powerOnHours.toLocaleString(locale())} unit={t("saat")} />
          </div>
          <div className="num mt-3 flex flex-wrap gap-x-5 gap-y-1 text-xs text-dim">
            <span>{t("Okunan:")} {fmtSize(n.dataReadGb)}</span>
            <span>{t("Yedek alan: %{value} (eşik %{threshold})", { value: n.availableSparePct, threshold: n.spareThresholdPct })}</span>
            <span>{t("Açılma:")} {n.powerCycles.toLocaleString(locale())}</span>
            <span>{t("Beklenmedik kapanma:")} {n.unsafeShutdowns.toLocaleString(locale())}</span>
            <span className={n.mediaErrors ? "text-hot" : undefined}>{t("Medya hatası:")} {n.mediaErrors}</span>
          </div>
        </>
      ) : (
        <div className="text-xs leading-relaxed text-dim">
          {t("Bu sürücünün SMART bilgisi yönetici izni olmadan okunamıyor. Sensör köprüsü yönetici olarak çalışırken sıcaklık ve ömür değerleri Sensörler sayfasında görünür.")}
        </div>
      )}
      {d.notes.length > 0 && (
        <ul className="mt-2 list-inside list-disc text-xs text-warn">
          {d.notes.map((note, i) => (
            <li key={i}>{tb(note)}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Physical drives with their health log (NVMe without admin). */
export function DiskHealthCard() {
  const disks = usePoll<DiskHealth[]>(() => api.getDiskHealth(), 60_000);
  return (
    <Card title={t("Disk Sağlığı")} icon={<HeartPulse />} className="col-span-12" bodyClass="flex flex-col gap-4">
      {disks.data?.length ? disks.data.map((d) => <Drive key={d.index} d={d} />) : <Empty>{disks.error ?? (disks.data ? t("Fiziksel disk bulunamadı") : t("Okunuyor…"))}</Empty>}
      <p className="text-[11px] leading-snug text-faint">
        {t("“Kalan ömür”, üreticinin öngördüğü toplam yazma miktarına göre hesaplanır; sıfıra inince disk hemen bozulmaz ama yedek almak iyi olur.")}
      </p>
    </Card>
  );
}
