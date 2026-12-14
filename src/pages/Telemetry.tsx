import { Download, FolderOpen, MonitorUp } from "lucide-react";
import { api } from "../lib/api";
import { call, toast, useSettings } from "../lib/store";
import { TelemetryPanel } from "../components/TelemetryPanel";
import { Btn, PageHeader, cx } from "../components/ui";

export default function Telemetry() {
  const [settings, update] = useSettings();
  const logging = settings?.sensorLog ?? false;

  const exportNow = async () => {
    const path = await call(api.exportTelemetry());
    if (path) toast("Son 5 dakika kaydedildi: " + path, "ok");
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title="Telemetri"
        sub="Canlı izleme paneli — ayrı pencereyi ikinci monitöre sürükleyip tam ekran yapabilirsiniz"
        right={
          <div className="flex items-center gap-2">
            <Btn
              onClick={() => settings && update({ sensorLog: !logging })}
              disabled={!settings}
              title="Her saniyenin sensör değerlerini günlük bir CSV dosyasına yazar (14 gün saklanır)"
            >
              <span className={cx("size-2 rounded-full", logging ? "pulse bg-hot" : "bg-faint")} />
              {logging ? "Kaydı durdur" : "Sürekli kaydet"}
            </Btn>
            <Btn onClick={() => void exportNow()} title="Bellekteki son 5 dakikayı CSV olarak kaydeder">
              <Download /> Son 5 dk'yı kaydet
            </Btn>
            <Btn variant="ghost" onClick={() => void call(api.openSensorLogFolder())} title="Kayıt klasörünü aç">
              <FolderOpen />
            </Btn>
            <Btn variant="primary" onClick={() => void call(api.openTelemetryWindow())}>
              <MonitorUp /> İkinci monitör panelini aç
            </Btn>
          </div>
        }
      />
      <div className="min-h-0 flex-1">
        <TelemetryPanel />
      </div>
    </div>
  );
}
