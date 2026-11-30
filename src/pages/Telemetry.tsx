import { MonitorUp } from "lucide-react";
import { api } from "../lib/api";
import { call } from "../lib/store";
import { TelemetryPanel } from "../components/TelemetryPanel";
import { Btn, PageHeader } from "../components/ui";

export default function Telemetry() {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title="Telemetri"
        sub="Canlı izleme paneli — ayrı pencereyi ikinci monitöre sürükleyip tam ekran yapabilirsiniz"
        right={
          <Btn variant="primary" onClick={() => void call(api.openTelemetryWindow())}>
            <MonitorUp /> İkinci monitör panelini aç
          </Btn>
        }
      />
      <div className="min-h-0 flex-1">
        <TelemetryPanel />
      </div>
    </div>
  );
}
