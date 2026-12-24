import { useSettings } from "../lib/store";
import type { GuardConfig } from "../lib/types";
import { t } from "../lib/i18n";
import { Btn } from "./ui";
import { Group, NumberRow, Row, SwitchRow } from "./SettingsRows";

const limit = (n: number) => (n <= 0 ? 0 : Math.min(110, Math.max(70, n)));
const minutes = (n: number) => Math.min(30, Math.max(1, n));

/** Warnings about stopped fans, and what happens at critical heat. */
export function CoolingGuardCard() {
  const [settings, update] = useSettings();
  if (!settings) return null;
  const cfg = settings.guard;
  const set = (patch: Partial<GuardConfig>) => update({ guard: { ...cfg, ...patch } });

  return (
    <>
      <Group title={t("Duran fan")}>
        <SwitchRow
          checked={cfg.fanAlert}
          onChange={(v) => set({ fanAlert: v })}
          label={t("Fan ya da pompa durunca uyar")}
          hint={t("Dönen bir fan durursa bildirir. Boş fan girişleri ve serinken kendi duran ekran kartı fanları sayılmaz.")}
        />
        {cfg.ignoredFans.length > 0 && (
          <Row label={t("{n} fan için uyarı kapalı.", { n: cfg.ignoredFans.length })}>
            <Btn small onClick={() => set({ ignoredFans: [] })}>
              {t("Yeniden uyar")}
            </Btn>
          </Row>
        )}
      </Group>
      <Group title={t("Kritik sıcaklık")} note={t("Sınırlar 70–110°C arası olabilir, 0 kapatır. Soğutma koruması sensör köprüsü çalışırken uygulanır.")}>
        <NumberRow label={t("İşlemci sınırı")} unit="°C" zeroOff value={cfg.cpuC} min={0} max={110} fix={limit} onCommit={(n) => set({ cpuC: n })} />
        <NumberRow label={t("Ekran kartı sınırı")} unit="°C" zeroOff value={cfg.gpuC} min={0} max={110} fix={limit} onCommit={(n) => set({ gpuC: n })} />
        <SwitchRow
          checked={cfg.boost}
          onChange={(v) => set({ boost: v })}
          label={t("Kritik sıcaklıkta bütün fanları %100 yap")}
          hint={t("Sıcaklık 5 saniye sınırda kalırsa başlar; sınırın 10°C altına inince fanlar önceki ayarına döner.")}
        />
        <SwitchRow
          checked={cfg.shutdown}
          onChange={(v) => set({ shutdown: v })}
          label={t("Soğumazsa bilgisayarı kapat")}
          hint={t("Kapanmadan 60 saniye önce haber verir; iptal edebilirsiniz. İptal edilmezse kaydedilmemiş işler kaybolur. Bazı işlemciler ağır yükte uzun süre 95°C'de çalışır; öyleyse bunu kapalı tutun.")}
        />
        {cfg.shutdown && <NumberRow label={t("Kapatmadan önce beklenecek süre")} unit={t("dk@@birim")} value={cfg.shutdownMinutes} min={1} max={30} fix={minutes} onCommit={(n) => set({ shutdownMinutes: n })} />}
      </Group>
    </>
  );
}
