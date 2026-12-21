import { useEffect, useState, type ReactNode } from "react";
import { BatteryCharging, BatteryFull, BatteryLow, BatteryMedium, FileText, Loader2 } from "lucide-react";
import { api } from "../lib/api";
import { call } from "../lib/store";
import { DASH, fmt } from "../lib/format";
import { t } from "../lib/i18n";
import type { BatteryInfo, BatteryState } from "../lib/types";
import { Bar } from "./charts";
import { Badge, Btn, Card, Stat } from "./ui";

const POLL_MS = 3000;

const STATE: Record<BatteryState, { label: string; tone: "ok" | "warn" | "accent" | "dim" }> = {
  charging: { label: t("Şarj oluyor"), tone: "ok" },
  discharging: { label: t("Pilde"), tone: "warn" },
  full: { label: t("Dolu"), tone: "accent" },
  idle: { label: t("Prizde, şarj etmiyor"), tone: "dim" },
};

function healthColor(p: number | null): string {
  if (p == null) return "var(--color-dim)";
  if (p >= 80) return "var(--color-accent)";
  if (p >= 60) return "var(--color-warn)";
  return "var(--color-hot)";
}

function chargeColor(p: number | null): string {
  if (p == null) return "var(--color-dim)";
  if (p <= 10) return "var(--color-hot)";
  if (p <= 25) return "var(--color-warn)";
  return "var(--color-accent)";
}

const wh = (mwh: number | null) => (mwh == null ? DASH : (mwh / 1000).toFixed(1) + " Wh");

function fmtMinutes(m: number | null): string {
  if (m == null) return DASH;
  const h = Math.floor(m / 60);
  return h ? t("{h} sa {m} dk", { h, m: m % 60 }) : t("{m} dk", { m });
}

function Row({ k, v }: { k: string; v: string }) {
  return (
    <div className="flex items-baseline justify-between gap-4 border-b border-line/60 py-2 text-[13px] last:border-0">
      <span className="shrink-0 text-dim">{k}</span>
      <span className="num selectable min-w-0 truncate text-right">{v || DASH}</span>
    </div>
  );
}

function BatteryIcon({ b }: { b: BatteryInfo }) {
  if (b.state === "charging") return <BatteryCharging />;
  const c = b.chargePct ?? 100;
  return c >= 80 ? <BatteryFull /> : c >= 30 ? <BatteryMedium /> : <BatteryLow />;
}

function One({ b, title, report }: { b: BatteryInfo; title: string; report: ReactNode }) {
  const st = STATE[b.state] ?? STATE.idle;
  const rate = b.rateMw == null || b.rateMw === 0 ? null : b.rateMw / 1000;
  const timeLabel = b.state === "charging" ? t("Dolmasına") : t("Bitmesine");
  const label = [b.manufacturer, b.name].filter((s) => s && !/^(oem|standard)$/i.test(s)).join(" ");
  return (
    <Card
      title={title}
      icon={<BatteryIcon b={b} />}
      className="col-span-12"
      right={
        <>
          <Badge tone={st.tone}>{st.label}</Badge>
          {report}
        </>
      }
    >
      <div className="grid grid-cols-2 gap-x-6 gap-y-4 md:grid-cols-4">
        <div className="min-w-0">
          <Stat label={t("Şarj")} value={fmt(b.chargePct, 0)} unit="%" color={chargeColor(b.chargePct)} big />
          <Bar value={b.chargePct} color={chargeColor(b.chargePct)} className="mt-2" />
        </div>
        <div className="min-w-0">
          <Stat label={t("Sağlık")} value={fmt(b.healthPct, 0)} unit="%" color={healthColor(b.healthPct)} big />
          <Bar value={b.healthPct} color={healthColor(b.healthPct)} className="mt-2" />
        </div>
        <Stat
          label={b.state === "charging" ? t("Şarj gücü") : t("Tüketim")}
          value={rate == null ? DASH : Math.abs(rate).toFixed(1)}
          unit={rate == null ? undefined : "W"}
          big
        />
        <Stat label={timeLabel} value={b.state === "charging" || b.state === "discharging" ? fmtMinutes(b.minutesLeft) : DASH} big />
      </div>
      <div className="mt-4 grid grid-cols-1 gap-x-6 md:grid-cols-2">
        <div>
          <Row k={t("Tasarım kapasitesi")} v={wh(b.designMwh)} />
          <Row k={t("Tam şarj kapasitesi")} v={wh(b.fullMwh)} />
          <Row k={t("Kalan enerji")} v={wh(b.remainingMwh)} />
        </div>
        <div>
          <Row k={t("Döngü sayısı")} v={b.cycleCount == null ? t("Bildirilmiyor") : String(b.cycleCount)} />
          <Row k={t("Voltaj")} v={b.voltageMv == null ? DASH : (b.voltageMv / 1000).toFixed(2) + " V"} />
          <Row k={t("Kimya / Model")} v={[b.chemistry, label].filter(Boolean).join(" · ")} />
        </div>
      </div>
      {b.fullMwh != null && b.fullMwh === b.designMwh && (
        <p className="mt-3 text-xs leading-relaxed text-faint">
          {t("Pil, tam şarj kapasitesini tasarım kapasitesiyle aynı bildiriyor. Bazı dizüstüler bu değeri güncellemez; gerçek yıpranma burada görünmeyebilir.")}
        </p>
      )}
    </Card>
  );
}

/** Live battery card(s) for laptops; renders nothing when the system has no battery. */
export function BatteryCard() {
  const [batteries, setBatteries] = useState<BatteryInfo[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    const load = () =>
      api
        .getBatteries()
        .then((b) => alive && setBatteries(b))
        .catch(() => {});
    load();
    const t = setInterval(load, POLL_MS);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, []);

  const openReport = async () => {
    setBusy(true);
    await call(api.openBatteryReport());
    setBusy(false);
  };

  const report = (
    <Btn small onClick={openReport} disabled={busy} title={t("Windows'un pil raporunu (powercfg) oluşturup tarayıcıda açar: kapasite geçmişi, kullanım ve süre tahminleri")}>
      {busy ? <Loader2 className="animate-spin" /> : <FileText />}
      {t("Pil raporu")}
    </Btn>
  );

  return (
    <>
      {batteries.map((b, i) => (
        <One key={i} b={b} title={batteries.length > 1 ? t("Pil {n}", { n: i + 1 }) : t("Pil")} report={report} />
      ))}
    </>
  );
}
