import { useEffect, useState } from "react";
import { Clock } from "lucide-react";
import { t } from "../lib/i18n";
import { useSettings } from "../lib/store";
import type { LightSchedule } from "../lib/types";
import { Card, Field, Input, Toggle } from "./ui";

const DEFAULTS: LightSchedule = { offWhenLocked: false, idleMinutes: 0, hoursEnabled: false, offFrom: "23:00", offTo: "07:00" };
const HHMM = /^([01]?\d|2[0-3]):[0-5]\d$/;

/** When to switch the lights off by themselves; the chosen mode returns afterwards. */
export function LightScheduleCard() {
  const [settings, update] = useSettings();
  const cfg = { ...DEFAULTS, ...settings?.lightSchedule };
  const [idle, setIdle] = useState(String(cfg.idleMinutes));
  const [from, setFrom] = useState(cfg.offFrom);
  const [to, setTo] = useState(cfg.offTo);

  useEffect(() => {
    setIdle(String(cfg.idleMinutes));
    setFrom(cfg.offFrom);
    setTo(cfg.offTo);
  }, [cfg.idleMinutes, cfg.offFrom, cfg.offTo]);

  if (!settings) return null;
  const set = (patch: Partial<LightSchedule>) => update({ lightSchedule: { ...cfg, ...patch } });

  const commitIdle = () => {
    const n = Math.min(240, Math.max(0, Math.round(Number(idle) || 0)));
    setIdle(String(n));
    if (n !== cfg.idleMinutes) set({ idleMinutes: n });
  };
  const commitTime = (key: "offFrom" | "offTo", raw: string, reset: (v: string) => void) => {
    const v = raw.trim().padStart(5, "0");
    if (!HHMM.test(v) || v === (key === "offFrom" ? cfg.offTo : cfg.offFrom)) return reset(cfg[key]);
    reset(v);
    if (v !== cfg[key]) set({ [key]: v });
  };
  const timeInput = (key: "offFrom" | "offTo", value: string, setter: (v: string) => void) => (
    <Input
      className="num w-20 text-center"
      value={value}
      maxLength={5}
      placeholder={t("SS:DD")}
      disabled={!cfg.hoursEnabled}
      onChange={(e) => setter(e.target.value)}
      onBlur={() => commitTime(key, value, setter)}
      onKeyDown={(e) => e.key === "Enter" && commitTime(key, value, setter)}
    />
  );

  return (
    <Card title={t("Işık Zamanlaması")} icon={<Clock />}>
      <Toggle
        checked={cfg.offWhenLocked}
        onChange={(v) => set({ offWhenLocked: v })}
        label={t("Ekran kilitlenince ışıkları kapat")}
        hint={t("Kilit açılınca seçtiğiniz mod geri gelir.")}
      />
      <Field label={t("Boşta kalınca kapat (dakika, 0 = kapalı)")} hint={t("Bu kadar süre klavye ya da fare kullanılmazsa ışıklar kapanır; oyun oynarken sayılmaz.")}>
        <Input
          type="number"
          min={0}
          max={240}
          className="num w-20 text-right"
          value={idle}
          onChange={(e) => setIdle(e.target.value)}
          onBlur={commitIdle}
          onKeyDown={(e) => e.key === "Enter" && commitIdle()}
        />
      </Field>
      <Toggle
        checked={cfg.hoursEnabled}
        onChange={(v) => set({ hoursEnabled: v })}
        label={t("Belirli saatlerde kapat")}
        hint={t("Gece yarısını geçen aralıklar da olur (ör. 23:00 – 07:00).")}
      />
      <div className="flex items-center gap-2 pb-1 pl-1 text-[13px] text-dim">
        {timeInput("offFrom", from, setFrom)}
        <span>{t("ile")}</span>
        {timeInput("offTo", to, setTo)}
        <span>{t("arası")}</span>
      </div>
      <p className="mt-2 text-xs leading-snug text-faint">{t("Zamanlama, sensör köprüsü çalışırken uygulanır.")}</p>
    </Card>
  );
}
