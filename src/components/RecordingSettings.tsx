import { api } from "../lib/api";
import { call, toast, useSettings } from "../lib/store";
import { t } from "../lib/i18n";
import { Btn } from "./ui";
import { Group, Row, SwitchRow } from "./SettingsRows";

/** What the app writes down in the background. Shown in the settings and under the records. */
export function RecordingSettings({ onCleared }: { onCleared?: () => void }) {
  const [settings, update] = useSettings();
  if (!settings) return null;

  const clear = async () => {
    if (!window.confirm(t("Kayıtlı bütün yük geçmişi silinsin mi? Geri alınamaz."))) return;
    await call(api.clearLoadHistory().then(() => onCleared?.()), t("Yük geçmişi silindi"));
  };
  const exportNow = async () => {
    const path = await call(api.exportTelemetry());
    if (path) toast(t("Son 5 dakika kaydedildi: {path}", { path }), "ok");
  };

  return (
    <Group title={t("Kayıtlar")} note={t("Kayıtlar yalnızca bu bilgisayarda durur.")}>
      <SwitchRow
        checked={settings.loadHistory ?? true}
        onChange={(v) => update({ loadHistory: v })}
        label={t("Yük kaydı")}
        hint={t("İşlemci, ekran kartı ve bellek yükünü 10 saniyede bir, en çok kaynak kullanan programları dakikada bir kaydeder. 30 gün saklanır, en fazla 20 MB kadar yer tutar.")}
      />
      <Row label={t("Yük geçmişini sil")} hint={t("Kayıtlar sayfasındaki grafikler sıfırdan başlar. Oyun geçmişi silinmez.")}>
        <Btn small onClick={() => void clear()}>
          {t("Sil")}
        </Btn>
      </Row>
      <SwitchRow
        checked={settings.sensorLog ?? false}
        onChange={(v) => update({ sensorLog: v })}
        label={t("Saniyelik sensör kaydı (CSV)")}
        hint={t("Her saniyenin bütün sensör değerlerini günlük bir dosyaya yazar. Sorun ararken işe yarar, 14 gün saklanır.")}
      />
      <Row label={t("Sensör kayıtları")} hint={t("Son 5 dakika her zaman bellektedir, kayıt kapalıyken de dosyaya yazılabilir.")}>
        <Btn small variant="ghost" onClick={() => void call(api.openSensorLogFolder())}>
          {t("Klasörü aç")}
        </Btn>
        <Btn small onClick={() => void exportNow()}>
          {t("Son 5 dk'yı kaydet")}
        </Btn>
      </Row>
    </Group>
  );
}
