import { useState } from "react";
import { Check, Download, FolderOpen, LayoutGrid, MonitorUp } from "lucide-react";
import { api } from "../lib/api";
import { call, toast, useSettings } from "../lib/store";
import { TelemetryPanel } from "../components/TelemetryPanel";
import { Btn, PageHeader, cx } from "../components/ui";
import { t } from "../lib/i18n";

export default function Telemetry() {
  const [settings, update] = useSettings();
  const logging = settings?.sensorLog ?? false;
  const [editing, setEditing] = useState(false);

  const exportNow = async () => {
    const path = await call(api.exportTelemetry());
    if (path) toast(t("Son 5 dakika kaydedildi: {path}", { path }), "ok");
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Telemetri")}
        sub={t("Canlı değerler ve grafikler")}
        right={
          <div className="flex items-center gap-2">
            <Btn onClick={() => setEditing((e) => !e)} variant={editing ? "primary" : "default"} title={t("Paneldeki bileşenleri seç, sırala ve boyutlandır")}>
              {editing ? <Check /> : <LayoutGrid />}
              {editing ? t("Bitti") : t("Düzeni düzenle")}
            </Btn>
            <Btn
              onClick={() => settings && update({ sensorLog: !logging })}
              disabled={!settings}
              title={t("Her saniyenin sensör değerlerini günlük bir CSV dosyasına yazar (14 gün saklanır)")}
            >
              <span className={cx("size-2 rounded-full", logging ? "pulse bg-hot" : "bg-faint")} />
              {logging ? t("Kaydı durdur") : t("Sürekli kaydet")}
            </Btn>
            <Btn onClick={() => void exportNow()} title={t("Bellekteki son 5 dakikayı CSV olarak kaydeder")}>
              <Download /> {t("Son 5 dk'yı kaydet")}
            </Btn>
            <Btn variant="ghost" onClick={() => void call(api.openSensorLogFolder())} title={t("Kayıt klasörünü aç")}>
              <FolderOpen />
            </Btn>
            <Btn variant="primary" title={t("Ayrı bir pencere açar; ikinci monitöre sürükleyip F11 ile tam ekran yapabilirsiniz")} onClick={() => void call(api.openTelemetryWindow())}>
              <MonitorUp /> {t("İkinci monitör panelini aç")}
            </Btn>
          </div>
        }
      />
      <div className="min-h-0 flex-1">
        <TelemetryPanel editing={editing} />
      </div>
    </div>
  );
}
