import { useState } from "react";
import { Check, LayoutGrid, MonitorUp } from "lucide-react";
import { api } from "../lib/api";
import { call } from "../lib/store";
import { TelemetryPanel } from "../components/TelemetryPanel";
import { LoadHistoryView } from "../components/LoadHistoryView";
import { Btn, PageHeader, Segmented } from "../components/ui";
import { t } from "../lib/i18n";

export default function Telemetry() {
  const [view, setView] = useState<"live" | "log">("live");
  const [editing, setEditing] = useState(false);
  const live = view === "live";

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Telemetri")}
        sub={live ? t("Canlı değerler ve grafikler") : t("Arka planda kaydedilen yükler")}
        right={
          <div className="flex items-center gap-2">
            {live && (
              <>
                <Btn onClick={() => setEditing((e) => !e)} variant={editing ? "primary" : "default"} title={t("Paneldeki bileşenleri seç, sırala ve boyutlandır")}>
                  {editing ? <Check /> : <LayoutGrid />}
                  {editing ? t("Bitti") : t("Düzeni düzenle")}
                </Btn>
                <Btn title={t("Ayrı bir pencere açar; ikinci monitöre sürükleyip F11 ile tam ekran yapabilirsiniz")} onClick={() => void call(api.openTelemetryWindow())}>
                  <MonitorUp /> {t("İkinci monitör panelini aç")}
                </Btn>
              </>
            )}
            <Segmented
              value={view}
              onChange={setView}
              options={[
                { value: "live", label: t("Canlı") },
                { value: "log", label: t("Kayıtlar") },
              ]}
            />
          </div>
        }
      />
      <div className="min-h-0 flex-1">
        {live ? <TelemetryPanel editing={editing} /> : <LoadHistoryView />}
      </div>
    </div>
  );
}
