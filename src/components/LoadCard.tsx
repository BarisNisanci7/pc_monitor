import { useState } from "react";
import { Activity } from "lucide-react";
import { api } from "../lib/api";
import { usePoll, useSettings, useTelemetry } from "../lib/store";
import { pct, tail } from "../lib/format";
import { clockTime, liveTime } from "../lib/chartTime";
import { LOAD } from "../lib/types";
import type { LoadHistory } from "../lib/types";
import { C_CPU, C_GPU, C_RAM, LineChart, Readout } from "./charts";
import type { Series } from "./charts";
import { Btn, Card, Segmented } from "./ui";
import { t } from "../lib/i18n";

/** The last minute and a half live, and further back from the load history. */
type Range = "90" | "300" | "3600" | "86400";
const BUCKET: Record<Range, number> = { "90": 1, "300": 1, "3600": 20, "86400": 300 };

const lines = (cpu: Series["data"], gpu: Series["data"], ram: Series["data"]): Series[] => [
  { label: "CPU", data: cpu, color: C_CPU, fill: true },
  { label: "GPU", data: gpu, color: C_GPU, fill: true },
  { label: "RAM", data: ram, color: C_RAM },
];

/** Processor, graphics card and memory load in %, from the last minute and a half to a day. */
export function LoadCard({ className }: { className?: string }) {
  const samples = useTelemetry();
  const [settings, update] = useSettings();
  const [range, setRange] = useState<Range>("90");
  const seconds = Number(range);
  const past = seconds > 300;
  const log = usePoll<LoadHistory | null>(
    async () => {
      if (!past) return null;
      const to = Math.floor(Date.now() / 1000);
      return api.getLoadHistory(to - seconds, to, BUCKET[range]);
    },
    past ? 20_000 : null,
    [range],
  );
  // The answer for the range picked before this one is not shown under this one's name.
  const h = past && log.data && log.data.to - log.data.from === seconds ? log.data : null;
  const win = past ? [] : tail(samples, seconds);
  const series = h
    ? lines(h.series[LOAD.cpu], h.series[LOAD.gpu], h.series[LOAD.ram])
    : lines(
        win.map((x) => x?.cpu.usage),
        win.map((x) => x?.gpu?.usage),
        win.map((x) => (x ? pct(x.mem.usedMb, x.mem.totalMb) : null)),
      );
  const empty = past && h?.recordedS === 0;

  return (
    <Card
      title={t("Yük")}
      icon={<Activity />}
      className={className}
      right={
        <Segmented<Range>
          value={range}
          onChange={setRange}
          options={[
            { value: "90", label: t("90 sn") },
            { value: "300", label: t("5 dk") },
            { value: "3600", label: t("1 saat") },
            { value: "86400", label: t("24 saat") },
          ]}
        />
      }
    >
      {empty ? (
        <div className="mx-auto flex h-52 max-w-md flex-col items-center justify-center gap-3 text-center text-[13px] leading-relaxed text-dim">
          {settings?.loadHistory === false ? (
            <>
              {t("Yük kaydı kapalı, bu yüzden geriye dönük veri yok.")}
              <Btn small onClick={() => update({ loadHistory: true })}>
                {t("Yük kaydını aç")}
              </Btn>
            </>
          ) : (
            t("Henüz kayıt yok. Yükler arka planda kaydediliyor, grafik birkaç dakika içinde dolmaya başlar.")
          )}
        </div>
      ) : (
        <div className="flex h-52 flex-col gap-3">
          <Readout series={series} unit="%" peakOnly={h ? [h.stats[LOAD.cpu], h.stats[LOAD.gpu], h.stats[LOAD.ram]] : undefined} />
          <LineChart className="flex-1" max={100} unit="%" series={series} time={h ? clockTime(h.from, h.to, h.bucketS) : liveTime(seconds)} />
        </div>
      )}
    </Card>
  );
}
