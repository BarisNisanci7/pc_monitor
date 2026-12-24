import { useEffect, useState } from "react";
import { ShieldAlert } from "lucide-react";
import { useSettings } from "../lib/store";
import type { GuardConfig } from "../lib/types";
import { t } from "../lib/i18n";
import { Btn, Card, Field, Input, Toggle } from "./ui";

/** Saved on blur or Enter; `fix` turns whatever was typed into an accepted value. */
function NumberInput({ value, min, max, disabled, label, fix, onCommit }: { value: number; min: number; max: number; disabled?: boolean; label: string; fix: (n: number) => number; onCommit: (n: number) => void }) {
  const [raw, setRaw] = useState(String(value));
  useEffect(() => setRaw(String(value)), [value]);
  const commit = () => {
    const n = fix(Math.round(Number(raw) || 0));
    setRaw(String(n));
    if (n !== value) onCommit(n);
  };
  return <Input type="number" min={min} max={max} disabled={disabled} aria-label={label} className="num w-24 text-right" value={raw} onChange={(e) => setRaw(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && commit()} />;
}

const limit = (n: number) => (n <= 0 ? 0 : Math.min(110, Math.max(70, n)));
const minutes = (n: number) => Math.min(30, Math.max(1, n));

/** Warnings about stopped fans, and what happens at critical heat. */
export function CoolingGuardCard() {
  const [settings, update] = useSettings();
  if (!settings) return null;
  const cfg = settings.guard;
  const set = (patch: Partial<GuardConfig>) => update({ guard: { ...cfg, ...patch } });
  const cpuLabel = t("İşlemci için kritik sıcaklık (°C, 0 = kapalı)");
  const gpuLabel = t("Ekran kartı için kritik sıcaklık (°C, 0 = kapalı)");
  const timeLabel = t("Kapatmadan önce beklenecek süre (dakika)");

  return (
    <Card title={t("Soğutma Koruması")} icon={<ShieldAlert />} className="col-span-12 lg:col-span-6">
      <Toggle
        checked={cfg.fanAlert}
        onChange={(v) => set({ fanAlert: v })}
        label={t("Fan ya da pompa durunca uyar")}
        hint={t("Dönen bir fan durursa bildirir. Boş fan girişleri ve serinken kendi duran ekran kartı fanları sayılmaz. Sensör köprüsü gerekir.")}
      />
      {cfg.ignoredFans.length > 0 && (
        <div className="flex items-center gap-3 pb-2 text-xs text-dim">
          <span>{t("{n} fan için uyarı kapalı.", { n: cfg.ignoredFans.length })}</span>
          <Btn small onClick={() => set({ ignoredFans: [] })}>
            {t("Yeniden uyar")}
          </Btn>
        </div>
      )}
      <Toggle
        checked={cfg.boost}
        onChange={(v) => set({ boost: v })}
        label={t("Kritik sıcaklıkta bütün fanları %100 yap")}
        hint={t("Sıcaklık 5 saniye sınırda kalırsa başlar. Sınırın 10°C altına inince fanlar önceki ayarına döner. Sensör köprüsü gerekir.")}
      />
      <Field label={cpuLabel}>
        <NumberInput label={cpuLabel} value={cfg.cpuC} min={0} max={110} fix={limit} onCommit={(n) => set({ cpuC: n })} />
      </Field>
      <Field label={gpuLabel} hint={t("70–110 arası bir sınır girin.")}>
        <NumberInput label={gpuLabel} value={cfg.gpuC} min={0} max={110} fix={limit} onCommit={(n) => set({ gpuC: n })} />
      </Field>
      <Toggle
        checked={cfg.shutdown}
        onChange={(v) => set({ shutdown: v })}
        label={t("Soğumazsa bilgisayarı kapat")}
        hint={t("Kapanmadan 60 saniye önce haber verir; iptal edebilirsiniz. İptal edilmezse kaydedilmemiş işler kaybolur. Bazı işlemciler ağır yükte uzun süre 95°C'de çalışır; öyleyse bunu kapalı tutun.")}
      />
      <Field label={timeLabel}>
        <NumberInput label={timeLabel} value={cfg.shutdownMinutes} min={1} max={30} disabled={!cfg.shutdown} fix={minutes} onCommit={(n) => set({ shutdownMinutes: n })} />
      </Field>
    </Card>
  );
}
