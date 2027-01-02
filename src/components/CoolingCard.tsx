import { api } from "../lib/api";
import { call, usePoll } from "../lib/store";
import { locale, t } from "../lib/i18n";
import type { CoolingHealth } from "../lib/types";
import { Bar, LineChart } from "./charts";
import { Group } from "./SettingsRows";
import { Badge, Btn, Empty, Stat } from "./ui";

const STATE: Record<CoolingHealth["state"], { label: string; tone: "ok" | "warn" | "dim" }> = {
  collecting: { label: t("Veri toplanıyor"), tone: "dim" },
  ok: { label: t("Normal@@soğutma"), tone: "ok" },
  warmer: { label: t("Eskisinden sıcak"), tone: "warn" },
};

function PartRow({ h, onCleaned }: { h: CoolingHealth; onCleaned: () => void }) {
  const s = STATE[h.state];
  const diff = h.diffC;
  const trend = h.trend.map((p) => p.diffC);
  const date = (i: number) => new Date(h.trend[i].day * 86_400_000).toLocaleDateString(locale(), { day: "numeric", month: "short", timeZone: "UTC" });
  const span = Math.ceil(Math.max(6, ...trend.map((v) => Math.abs(v) * 1.2)));
  return (
    <div className="min-w-0 px-4 py-4">
      <div className="mb-3 flex min-h-7 items-center gap-2">
        <span className="text-[13px] font-medium">{h.part === "cpu" ? t("İşlemci") : t("Ekran kartı")}</span>
        <Badge tone={s.tone}>{s.label}</Badge>
        {h.readings > 0 && (
          <Btn small variant="ghost" className="ml-auto" onClick={onCleaned} title={t("Şimdiki sıcaklıkları yeni normal kabul eder")}>
            {t("Temizledim, baştan başla")}
          </Btn>
        )}
      </div>
      {diff != null ? (
        <>
          <Stat label={t("Aynı yükte ilk günlere göre")} value={`${diff > 0 ? "+" : ""}${diff.toFixed(1)}`} unit="°C" color={h.state === "warmer" ? "var(--color-warn)" : "var(--color-ok)"} />
          {trend.length > 1 && <LineChart className="mt-3 h-32" min={-span} max={span} unit="°C" digits={1} time={{ ticks: [0, 1].map((at) => ({ at, label: date(at * (trend.length - 1)) })), name: date }} series={[{ label: t("Fark"), data: trend, color: "var(--color-accent)" }]} />}
        </>
      ) : (
        <>
          <Bar value={Math.min(100, (h.days / h.needDays) * 100)} />
          <p className="mt-2 text-xs leading-relaxed text-dim">
            {h.readings === 0
              ? t("Henüz ölçüm yok. Bir dakika boyunca sabit yük altında kalınca ilk ölçüm alınır.")
              : h.days < h.needDays
                ? t("{days}. gün, {n} ölçüm. Karşılaştırma en erken {need}. günde başlar.", { days: h.days, n: h.readings, need: h.needDays })
                : t("{n} ölçüm var ama son bir haftada benzer yükte yeterli ölçüm yok.", { n: h.readings })}
          </p>
        </>
      )}
    </div>
  );
}

export const useCooling = () => usePoll<CoolingHealth[]>(() => api.getCooling(), 60_000);

/** How warm CPU and GPU run at the same load, compared with the first weeks. */
export function CoolingCard({ cooling: { data, error, refresh } }: { cooling: ReturnType<typeof useCooling> }) {
  const cleaned = async (part: CoolingHealth["part"]) => {
    if (!window.confirm(t("Önceki ölçümler artık karşılaştırılmayacak ve yeni normal bugünden itibaren öğrenilecek. Devam edilsin mi?"))) return;
    await call(api.restartCooling(part));
    void refresh();
  };
  return (
    <Group
      title={t("Soğutma sağlığı")}
      note={t("Yalnızca aynı güç tüketimi ve aynı fan ayarındaki sıcaklıklar karşılaştırılır. Oda sıcaklığı da sonucu etkiler: yazın birkaç derece artış normaldir. İşlemci için sensör köprüsü gerekir.")}
    >
      {data ? data.map((h) => <PartRow key={h.part} h={h} onCleaned={() => void cleaned(h.part)} />) : <Empty>{error ?? t("Okunuyor…")}</Empty>}
    </Group>
  );
}
