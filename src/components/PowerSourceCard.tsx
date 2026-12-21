import { PlugZap } from "lucide-react";
import { api } from "../lib/api";
import { useHardware, usePoll, useSettings } from "../lib/store";
import { t } from "../lib/i18n";
import type { BatteryInfo, PowerPlan, PowerSourceConfig } from "../lib/types";
import { Badge, Card, Select, Toggle } from "./ui";

const DEFAULTS: PowerSourceConfig = { enabled: false, acPlan: "none", batteryPlan: "none", acRefreshHz: 0, batteryRefreshHz: 0 };

/** Laptop only: a power plan and a refresh rate for "plugged in" and for "on battery". */
export function PowerSourceCard() {
  const hw = useHardware();
  const [settings, update] = useSettings();
  const plans = usePoll<PowerPlan[]>(() => api.listPowerPlans(), null);
  const batteries = usePoll<BatteryInfo[]>(() => api.getBatteries(), 5000);
  if (!hw?.isLaptop || !settings) return null;

  const cfg = { ...DEFAULTS, ...settings.powerSource };
  const set = (patch: Partial<PowerSourceConfig>) => update({ powerSource: { ...cfg, ...patch } });
  const primary = hw.monitors.find((m) => m.primary) ?? hw.monitors[0];
  const rates = primary?.refreshRates ?? [];
  const onAc = batteries.data?.[0]?.onAc;

  const planOptions = (current: string) => [
    { value: "none", label: t("Değiştirme") },
    ...(plans.data ?? []).map((p) => ({ value: p.guid, label: p.name })),
    ...(current !== "none" && plans.data && !plans.data.some((p) => p.guid === current) ? [{ value: current, label: current }] : []),
  ];
  const rateOptions = (current: number) => [
    { value: "0", label: t("Değiştirme") },
    ...rates.map((r) => ({ value: String(r), label: `${r} Hz` })),
    ...(current && !rates.includes(current) ? [{ value: String(current), label: `${current} Hz` }] : []),
  ];
  const off = !cfg.enabled;

  return (
    <Card
      title={t("Güç Kaynağı")}
      icon={<PlugZap />}
      className="col-span-12 lg:col-span-6"
      right={onAc != null && <Badge tone={onAc ? "ok" : "warn"}>{onAc ? t("Şu an prizde") : t("Şu an pilde")}</Badge>}
    >
      <Toggle
        checked={cfg.enabled}
        onChange={(v) => set({ enabled: v })}
        label={t("Prize takılınca / çekilince otomatik değiştir")}
        hint={t("Fiş takılıp çekildiğinde ve uygulama açıldığında uygulanır; arada elle yaptığın değişikliğe karışmaz. Oyun modu güç planını değiştirdiyse yeni plan oyun bitince uygulanır.")}
      />
      <div className="grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-3 gap-y-2 py-2 text-[13px]">
        <span />
        <span className="text-xs text-dim">{t("Prizde")}</span>
        <span className="text-xs text-dim">{t("Pilde")}</span>

        <span>{t("Güç planı")}</span>
        <Select value={cfg.acPlan} onChange={(v) => set({ acPlan: v })} options={planOptions(cfg.acPlan)} disabled={off} className="w-40" />
        <Select value={cfg.batteryPlan} onChange={(v) => set({ batteryPlan: v })} options={planOptions(cfg.batteryPlan)} disabled={off} className="w-40" />

        <span className="min-w-0 truncate" title={primary?.name}>
          {t("Ekran yenileme hızı")}
        </span>
        <Select value={String(cfg.acRefreshHz)} onChange={(v) => set({ acRefreshHz: Number(v) })} options={rateOptions(cfg.acRefreshHz)} disabled={off || rates.length < 2} className="w-40" />
        <Select value={String(cfg.batteryRefreshHz)} onChange={(v) => set({ batteryRefreshHz: Number(v) })} options={rateOptions(cfg.batteryRefreshHz)} disabled={off || rates.length < 2} className="w-40" />
      </div>
      <p className="text-xs leading-snug text-dim">
        {primary ? t("Yenileme hızı ana ekrana uygulanır ({w}×{h}). Pilde düşük yenileme hızı pil süresini belirgin uzatır.", { w: primary.width, h: primary.height }) : t("Yenileme hızı ana ekrana uygulanır. Pilde düşük yenileme hızı pil süresini belirgin uzatır.")}
        {plans.data && plans.data.length < 2 && " " + t("Bu bilgisayarda tek güç planı var; plan seçimi bir şey değiştirmez.")}
      </p>
    </Card>
  );
}
