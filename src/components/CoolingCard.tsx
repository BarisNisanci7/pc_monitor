import { Snowflake } from "lucide-react";
import { api } from "../lib/api";
import { call, usePoll } from "../lib/store";
import { t } from "../lib/i18n";
import type { CoolingHealth } from "../lib/types";
import { Bar, LineChart } from "./charts";
import { Badge, Btn, Card, Empty, Stat } from "./ui";

const STATE: Record<CoolingHealth["state"], { label: string; tone: "ok" | "warn" | "dim" }> = {
  collecting: { label: t("Veri toplanıyor"), tone: "dim" },
  ok: { label: t("Normal@@soğutma"), tone: "ok" },
  warmer: { label: t("Eskisinden sıcak"), tone: "warn" },
};

function PartRow({ h, onCleaned }: { h: CoolingHealth; onCleaned: () => void }) {
  const s = STATE[h.state];
  const diff = h.diffC;
  const trend = h.trend.map((p) => p.diffC);
  const span = Math.ceil(Math.max(6, ...trend.map((v) => Math.abs(v) * 1.2)));
  return (
    <div className="min-w-0">
      <div className="mb-3 flex items-center gap-2">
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
          {trend.length > 1 && <LineChart className="mt-3 h-24" stretch min={-span} max={span} unit="°" series={[{ data: trend, color: "var(--color-accent)" }]} />}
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

/** How warm CPU and GPU run at the same load, compared with the first weeks. */
export function CoolingCard() {
  const data = usePoll<CoolingHealth[]>(() => api.getCooling(), 60_000);
  const cleaned = async (part: CoolingHealth["part"]) => {
    if (!window.confirm(t("Önceki ölçümler artık karşılaştırılmayacak ve yeni normal bugünden itibaren öğrenilecek. Devam edilsin mi?"))) return;
    await call(api.restartCooling(part));
    void data.refresh();
  };
  return (
    <Card title={t("Soğutma sağlığı")} icon={<Snowflake />} className="col-span-12" bodyClass="flex flex-col gap-4">
      {data.data ? (
        <div className="grid grid-cols-1 gap-6 md:grid-cols-2">
          {data.data.map((h) => (
            <PartRow key={h.part} h={h} onCleaned={() => void cleaned(h.part)} />
          ))}
        </div>
      ) : (
        <Empty>{data.error ?? t("Okunuyor…")}</Empty>
      )}
      <p className="text-[11px] leading-snug text-faint">
        {t("Yalnızca aynı güç tüketimi ve aynı fan ayarındaki sıcaklıklar karşılaştırılır. Oda sıcaklığı da sonucu etkiler: yazın birkaç derece artış normaldir. İşlemci için sensör köprüsü gerekir.")}
      </p>
    </Card>
  );
}
