import { useEffect, useState } from "react";
import { SlidersHorizontal, Wind, Zap } from "lucide-react";
import { api } from "../lib/api";
import { FAN_PRESETS, fanPresetLabel } from "../lib/format";
import { t } from "../lib/i18n";
import { call, useHardware, usePoll, useSettings } from "../lib/store";
import type { BridgeState, PowerPlan, QuickProfile, QuickProfileId, QuickProfileView } from "../lib/types";
import { BrightnessSlider, useBrightness } from "./BrightnessCard";
import { LIGHT_MODES, LightPicker } from "./LightPicker";
import { useTurbo } from "./TurboBanner";
import { Btn, Card, Field, Modal, Segmented, Select } from "./ui";

const PROFILES: { value: QuickProfileId; label: string }[] = [
  { value: "silent", label: t("Sessiz") },
  { value: "balanced", label: t("Dengeli") },
  { value: "performance", label: t("Performans") },
];

const WAITING = { fans: t("fan profili"), plan: t("güç planı"), lights: t("aydınlatma") };

/** One click for fans, power plan, lighting and monitor brightness. */
export function QuickProfileCard({ className }: { className?: string }) {
  const [settings] = useSettings();
  const view = usePoll<QuickProfileView>(() => api.getQuickProfile(), 2000);
  const plans = usePoll<PowerPlan[]>(() => api.listPowerPlans(), null);
  const bridge = usePoll<BridgeState>(() => api.bridgeStatus(), 5000);
  const turbo = useTurbo();
  const monitors = useBrightness(false);
  const [editing, setEditing] = useState(false);
  const refresh = view.refresh;
  // Something changed on another page, in the tray or on the monitor.
  useEffect(() => void refresh(), [settings, monitors, refresh]);
  if (!settings) return null;

  const active = view.data?.active ?? null;
  const waiting = view.data?.waiting ?? [];
  const chosen = settings.quickProfiles.chosen;
  const p = active ? settings.quickProfiles[active] : null;
  const has = p && [
    p.fanPreset !== "none" && t("Fan: {name}", { name: fanPresetLabel(p.fanPreset) }),
    p.powerPlan !== "none" && plans.data?.some((x) => x.guid === p.powerPlan) && t("Güç planı: {name}", { name: plans.data.find((x) => x.guid === p.powerPlan)!.name }),
    p.rgb && t("Işık: {name}", { name: LIGHT_MODES.find((m) => m.value === p.rgb!.mode)?.label ?? p.rgb.mode }),
    monitors.screens.some((s) => s.key in p.brightness) &&
      t("Parlaklık: {value}", { value: [...new Set(monitors.screens.filter((s) => s.key in p.brightness).map((s) => t("%{n}", { n: p.brightness[s.key] })))].join(" / ") }),
  ].filter(Boolean);
  const idle = p && bridge.data && bridge.data.status !== "running" && (p.fanPreset !== "none" || p.rgb);

  return (
    <Card className={className} bodyClass="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3">
      <span className="flex items-center gap-2 text-[13px] font-semibold">
        <Zap className="size-4 text-accent" />
        {t("Hızlı profil")}
      </span>
      <Segmented<QuickProfileId | ""> value={active ?? ""} onChange={(id) => id && void call(api.chooseQuickProfile(id)).then(refresh)} options={PROFILES} />
      <span className="min-w-0 flex-1 text-xs leading-snug text-dim">
        {idle ? (
          <span className="text-warn">{t("Sensör köprüsü kapalı: fan ve ışık, köprü başlayınca değişir.")}</span>
        ) : waiting.length ? (
          <span className="text-warn">{t("Oyunun kendi ayarı geçerli; oyun bitince değişecek: {parts}.", { parts: waiting.map((w) => WAITING[w]).join(", ") })}</span>
        ) : has ? (
          has.join(" · ") || t("Bu profil hiçbir şeyi değiştirmiyor; düzenleyip seçim yapın.")
        ) : chosen ? (
          t("{name} seçiliydi, sonra bir ayar değişti.", { name: PROFILES.find((x) => x.value === chosen)?.label ?? chosen })
        ) : (
          t("Fan profili, güç planı, aydınlatma ve monitör parlaklığını birlikte değiştirir.")
        )}
      </span>
      <Btn small disabled={turbo != null} title={t("Bütün fanlar 2 dakika tam hızda, sonra eski ayarına döner.")} onClick={() => void call(api.toggleTurbo())}>
        <Wind /> {t("Turbo soğutma")}
      </Btn>
      <Btn small variant="ghost" onClick={() => setEditing(true)}>
        <SlidersHorizontal /> {t("Düzenle")}
      </Btn>
      {editing && (
        <Editor
          first={active ?? "silent"}
          plans={plans.data ?? []}
          onClose={() => {
            setEditing(false);
            void refresh();
          }}
        />
      )}
    </Card>
  );
}

function Editor({ first, plans, onClose }: { first: QuickProfileId; plans: PowerPlan[]; onClose: () => void }) {
  const [settings] = useSettings();
  const hw = useHardware();
  const { screens } = useBrightness(true);
  const [id, setId] = useState(first);
  const [draft, setDraft] = useState<Partial<Record<QuickProfileId, QuickProfile>>>({});
  if (!settings) return null;
  const p = draft[id] ?? settings.quickProfiles[id];
  const set = (patch: Partial<QuickProfile>) => setDraft({ ...draft, [id]: { ...p, ...patch } });

  const dims = Object.keys(p.brightness).length > 0;
  // Every connected monitor gets a value, so that what the sliders show is what is saved.
  const levels = (patch: Record<string, number>) => ({ ...p.brightness, ...Object.fromEntries(screens.map((s) => [s.key, p.brightness[s.key] ?? s.percent])), ...patch });

  const save = async () => {
    for (const x of PROFILES) {
      const d = draft[x.value];
      if (d) await call(api.editQuickProfile(x.value, d));
    }
    onClose();
  };

  return (
    <Modal title={t("Hızlı profilleri düzenle")} onClose={onClose}>
      <Segmented<QuickProfileId> value={id} onChange={setId} options={PROFILES} />
      <div className="mt-3">
        <Field label={t("Fan profili")}>
          <Select
            value={p.fanPreset}
            onChange={(v) => set({ fanPreset: v })}
            className="w-44"
            options={[{ value: "none", label: t("Değiştirme") }, ...FAN_PRESETS.map((x) => ({ value: x.value, label: x.label }))]}
          />
        </Field>
        <Field label={t("Güç planı")} hint={t("Ekranın kapanma ve uyku sürelerini de belirler.")}>
          <Select
            value={p.powerPlan}
            onChange={(v) => set({ powerPlan: v })}
            className="w-44"
            options={[
              { value: "none", label: t("Değiştirme") },
              ...plans.map((x) => ({ value: x.guid, label: x.name })),
              ...(p.powerPlan !== "none" && !plans.some((x) => x.guid === p.powerPlan) ? [{ value: p.powerPlan, label: t("Bu bilgisayarda yok") }] : []),
            ]}
          />
        </Field>
        <LightPicker key={id} value={p.rgb} onChange={(rgb) => set({ rgb })} usual={settings.rgb} keepLabel={t("Değiştirme")} />
        {(screens.length > 0 || dims) && (
          <Field label={t("Monitör parlaklığı")} hint={dims && !screens.some((s) => s.key in p.brightness) ? t("Ayarlandığı monitör bağlı değil.") : undefined}>
            <Select
              value={dims ? "set" : "keep"}
              onChange={(v) => set({ brightness: v === "set" ? levels({}) : {} })}
              className="w-44"
              options={[
                { value: "keep", label: t("Değiştirme") },
                { value: "set", label: t("Ayarla") },
              ]}
            />
          </Field>
        )}
        {dims && screens.map((s) => <BrightnessSlider key={s.key} name={s.name} value={p.brightness[s.key] ?? s.percent} onChange={(v) => set({ brightness: levels({ [s.key]: v }) })} />)}
      </div>
      <p className="mt-3 text-xs leading-relaxed text-dim">
        {t("Oyun sürerken oyunun kendi fan profili, güç planı ve aydınlatması geçerlidir; oyun bitince seçtiğiniz profil döner.")}
        {dims && " " + t("Monitör parlaklığı oyunda da hemen değişir.")}
        {hw?.isLaptop && settings.powerSource?.enabled && " " + t("Fiş takılıp çekilince Ayarlar > Güç Kaynağı'ndaki güç planı geçer.")}
      </p>
      <div className="mt-4 flex justify-end gap-2">
        <Btn variant="ghost" onClick={onClose}>
          {t("Vazgeç")}
        </Btn>
        <Btn variant="primary" onClick={() => void save()}>
          {t("Kaydet")}
        </Btn>
      </div>
    </Modal>
  );
}
