import { t } from "../lib/i18n";
import { fmtUnit } from "../lib/format";
import { useSettings } from "../lib/store";
import type { NightLimit } from "../lib/types";
import { HoursInput } from "./HoursInput";
import { Badge, Select, Toggle } from "./ui";

const STEPS = [30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90];

/** Quiet hours for the fans. `active` is the limit in force right now, %. */
export function NightFanLimit({ active }: { active: number | null }) {
  const [settings, update] = useSettings();
  if (!settings) return null;
  const cfg = settings.fanNight;
  const set = (patch: Partial<NightLimit>) => update({ fanNight: { ...cfg, ...patch } });
  const { boost, cpuC, gpuC } = settings.guard;
  const steps = STEPS.includes(cfg.maxPercent) ? STEPS : [...STEPS, cfg.maxPercent].sort((a, b) => a - b);

  return (
    <div className="mt-3 border-t border-line pt-1">
      <div className="flex flex-wrap items-center gap-x-4">
        <Toggle checked={cfg.enabled} onChange={(v) => set({ enabled: v })} label={t("Gece fan sınırı")} />
        {cfg.enabled && (
          <div className="flex flex-wrap items-center gap-2 py-1 text-[13px] text-dim">
            <HoursInput from={cfg.from} to={cfg.to} onChange={(from, to) => set({ from, to })} />
            <span className="ml-2">{t("en fazla")}</span>
            <Select value={String(cfg.maxPercent)} onChange={(v) => set({ maxPercent: Number(v) })} options={steps.map((n) => ({ value: String(n), label: fmtUnit(n, 0, "%") }))} />
          </div>
        )}
        {cfg.enabled && active != null && <Badge tone="accent">{t("Şu an etkin")}</Badge>}
      </div>
      {cfg.enabled &&
        (boost && cpuC > 0 && gpuC > 0 ? (
          <p className="pb-1 text-xs leading-snug text-dim">
            {t("Hazır profillere ve fan eğrilerine uygulanır; Otomatik profil, elle ayarlanan fanlar ve pompalar etkilenmez. Kritik sıcaklıkta fanlar yine %100 olur, sınır sonraki 30 dakika uygulanmaz.")}
          </p>
        ) : (
          <p className="pb-1 text-xs leading-snug text-warn">
            {t("Sınır şu an uygulanmıyor: Ayarlar > Soğutma Koruması'nda \"Kritik sıcaklıkta bütün fanları %100 yap\" ve iki sıcaklık sınırı açık olmalı.")}
          </p>
        ))}
    </div>
  );
}
