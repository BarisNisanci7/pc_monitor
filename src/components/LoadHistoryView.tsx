import { useEffect, useState } from "react";
import { Activity, ChevronLeft, ChevronRight, FileSpreadsheet, Gamepad2, ListTree, Thermometer, Zap } from "lucide-react";
import { api } from "../lib/api";
import { usePoll, useSettings } from "../lib/store";
import { fmtMb, fmtUnit } from "../lib/format";
import { clockTime, momentText, spanText } from "../lib/chartTime";
import { saveExcel } from "../lib/excel";
import { LOAD } from "../lib/types";
import type { LoadHistory, ProgramUse } from "../lib/types";
import { Bar, C_CPU, C_GPU, C_RAM, Legend, LineChart, Readout } from "./charts";
import { RecordingSettings } from "./RecordingSettings";
import { Btn, Card, Empty, Notice, Segmented } from "./ui";
import { t } from "../lib/i18n";

const HOUR = 3600;
const DAY = 24 * HOUR;
/** Length of the stretch on screen in seconds, and the seconds one point of it stands for. */
const RANGES = [
  { value: String(HOUR), label: t("1 saat"), bucket: 20 },
  { value: String(6 * HOUR), label: t("6 saat"), bucket: 60 },
  { value: String(DAY), label: t("24 saat"), bucket: 300 },
  { value: String(7 * DAY), label: t("7 gün"), bucket: 1800 },
  { value: String(30 * DAY), label: t("30 gün"), bucket: 7200 },
];

/** When games ran, under the plot and on its time scale. */
function GameStrip({ h }: { h: LoadHistory }) {
  const span = h.to - h.from;
  return (
    <div className="relative h-4 overflow-hidden rounded-sm bg-line/40">
      {h.games.map((g, i) => {
        const width = ((Math.min(g.to, h.to) - g.from) / span) * 100;
        return (
          <span
            key={i}
            title={`${g.name}, ${spanText(g.from * 1000, g.to * 1000)}`}
            className="absolute inset-y-0 min-w-0.5 truncate rounded-sm bg-accent/25 px-1.5 text-[10px] leading-4 text-text"
            style={{ left: `${((g.from - h.from) / span) * 100}%`, width: `${width}%` }}
          >
            {width > 6 ? g.name : ""}
          </span>
        );
      })}
    </div>
  );
}

function Programs({ list }: { list: ProgramUse[] }) {
  return (
    <table className="w-full text-[13px]">
      <thead className="text-xs text-dim">
        <tr className="border-b border-line">
          <th className="px-4 py-2 text-left font-medium">{t("Program")}</th>
          <th className="px-3 text-right font-medium" colSpan={2}>
            {t("Ortalama CPU")}
          </th>
          <th className="whitespace-nowrap px-3 text-right font-medium">{t("En yüksek CPU")}</th>
          <th className="whitespace-nowrap px-4 text-right font-medium">{t("En yüksek bellek")}</th>
        </tr>
      </thead>
      <tbody>
        {list.slice(0, 8).map((p) => (
          <tr key={p.name} className="border-b border-line/60 last:border-0 hover:bg-panel2/50">
            <td className="w-full max-w-0 truncate px-4 py-2">{p.name}</td>
            <td className="min-w-32 px-3">
              <Bar value={p.cpuAvg} color={C_CPU} className="h-1.5" />
            </td>
            <td className="num px-3 text-right">{fmtUnit(p.cpuAvg, 1, "%")}</td>
            <td className="num px-3 text-right text-dim">{fmtUnit(p.cpuMax, 1, "%")}</td>
            <td className="num whitespace-nowrap px-4 text-right text-dim">{fmtMb(p.memMaxMb)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** What was recorded in the background: loads, temperatures, power and the programs behind them. */
export function LoadHistoryView() {
  const [settings, update] = useSettings();
  const [range, setRange] = useState(String(DAY));
  // End of the stretch in unix seconds; null follows the clock.
  const [end, setEnd] = useState<number | null>(null);
  // Start of the chosen point in unix seconds: it stays itself while the stretch moves on.
  const [pickedAt, setPickedAt] = useState<number | null>(null);
  const { bucket } = RANGES.find((r) => r.value === range)!;
  const seconds = Number(range);
  const now = () => Math.floor(Date.now() / 1000);

  const log = usePoll<LoadHistory>(
    () => {
      const to = end ?? now();
      return api.getLoadHistory(to - seconds, to, bucket);
    },
    end === null ? Math.min(300, Math.max(30, bucket / 4)) * 1000 : null,
    [range, end],
  );
  const h = log.data && log.data.to - log.data.from === seconds ? log.data : null;
  // The programs of the chosen point, or of everything on screen.
  const inside = h && pickedAt !== null ? Math.floor((pickedAt - h.from) / bucket) : -1;
  const picked = h && inside >= 0 && inside < h.series[LOAD.cpu].length ? inside : null;
  const pick = (i: number) => h && setPickedAt(h.from + i * bucket);
  // They are written down by the minute, so a shorter point belongs to the minute it is in.
  const from = pickedAt !== null ? pickedAt - (pickedAt % 60) : h?.from;
  const to = pickedAt !== null ? pickedAt - (pickedAt % 60) + Math.max(bucket, 60) : h?.to;
  const [used, setUsed] = useState<ProgramUse[] | null>(null);
  useEffect(() => {
    if (from === undefined || to === undefined) return;
    let alive = true;
    api.getLoadPrograms(from, to).then(
      (r) => alive && setUsed(r),
      () => alive && setUsed([]),
    );
    return () => {
      alive = false;
    };
  }, [from, to]);

  const choose = (v: string) => {
    setRange(v);
    setPickedAt(null);
  };
  const step = (by: number) => {
    const next = (end ?? now()) + by * seconds;
    setEnd(next >= now() ? null : next);
    setPickedAt(null);
  };

  const series = (columns: number[]) =>
    columns.map((c) => ({
      label: c === LOAD.ram ? "RAM" : c === LOAD.gpu || c === LOAD.gpuTemp || c === LOAD.gpuPower ? "GPU" : "CPU",
      color: c === LOAD.ram ? C_RAM : c === LOAD.gpu || c === LOAD.gpuTemp || c === LOAD.gpuPower ? C_GPU : C_CPU,
      data: h?.series[c] ?? [],
      fill: c === LOAD.cpu || c === LOAD.gpu,
    }));
  const time = h ? clockTime(h.from, h.to, h.bucketS) : undefined;
  const load = series([LOAD.cpu, LOAD.gpu, LOAD.ram]);
  const small = (title: string, icon: React.ReactNode, columns: number[], unit: string, min: number, max?: number) => {
    const s = series(columns);
    return (
      <Card
        title={title}
        icon={icon}
        className="col-span-12 xl:col-span-6"
        right={<Legend items={s.map((x, i) => ({ color: x.color, label: x.label, value: h ? t("en yüksek {max}", { max: fmtUnit(h.stats[columns[i]].max, 0, unit) }) : undefined }))} />}
      >
        <LineChart className="h-44" min={min} max={max} unit={unit} series={s} time={time} picked={picked} onPick={pick} />
      </Card>
    );
  };

  return (
    <div className="flex h-full min-h-0 flex-col gap-4">
      <div className="flex shrink-0 flex-wrap items-center gap-3">
        <Segmented value={range} onChange={choose} options={RANGES} />
        <div className="flex items-center gap-1">
          <Btn small variant="ghost" onClick={() => step(-1)} title={t("Daha eski")} aria-label={t("Daha eski")}>
            <ChevronLeft />
          </Btn>
          <span className="num min-w-44 text-center text-[13px] text-dim">{h ? spanText(h.from * 1000, h.to * 1000) : "…"}</span>
          <Btn small variant="ghost" disabled={end === null} onClick={() => step(1)} title={t("Daha yeni")} aria-label={t("Daha yeni")}>
            <ChevronRight />
          </Btn>
        </div>
        <Btn className="ml-auto" disabled={!h?.recordedS} onClick={() => h && void saveExcel(t("yukler"), (path) => api.exportLoads(path, h.from, h.to))}>
          <FileSpreadsheet /> {t("Excel'e aktar")}
        </Btn>
      </div>
      <div className="-mr-2 grid min-h-0 flex-1 grid-cols-12 gap-4 overflow-auto pb-1 pr-2" style={{ gridAutoRows: "min-content" }}>
        {settings?.loadHistory === false && (
          <div className="col-span-12">
            <Notice>
              <div className="flex flex-wrap items-center gap-3">
                {t("Yük kaydı kapalı; yeni veri eklenmiyor.")}
                <Btn small className="ml-auto" onClick={() => update({ loadHistory: true })}>
                  {t("Yük kaydını aç")}
                </Btn>
              </div>
            </Notice>
          </div>
        )}
        {h && !h.recordedS ? (
          <Card className="col-span-12">
            <Empty>{end === null && settings?.loadHistory !== false ? t("Henüz kayıt yok. Yükler arka planda kaydediliyor, grafik birkaç dakika içinde dolmaya başlar.") : t("Bu aralıkta kayıt yok. PC Monitor kapalıyken veri toplanmaz.")}</Empty>
          </Card>
        ) : (
          <>
            <Card title={t("Yük")} icon={<Activity />} className="col-span-12" bodyClass="p-4" right={<span className="text-xs text-dim">{t("Ayrıntı için grafikte bir ana tıklayın")}</span>}>
              <div className="mb-3">
                <Readout series={load} unit="%" peakOnly={h ? [h.stats[LOAD.cpu], h.stats[LOAD.gpu], h.stats[LOAD.ram]] : load.map(() => ({ avg: null, max: null }))} />
              </div>
              <LineChart
                className="h-60"
                max={100}
                unit="%"
                series={load}
                time={time}
                picked={picked}
                onPick={pick}
                strip={h?.games.length ? <GameStrip h={h} /> : undefined}
                note={(i) => {
                  const a = h!.from + i * bucket;
                  const g = h!.games.find((x) => x.from < a + bucket && x.to > a);
                  return g && (
                    <div className="mt-1 flex items-center gap-1.5 whitespace-nowrap text-dim">
                      <Gamepad2 className="size-3" />
                      {g.name}
                    </div>
                  );
                }}
              />
            </Card>
            <Card
              title={pickedAt !== null ? t("{time}: en çok kaynak kullananlar", { time: bucket < 120 ? momentText(pickedAt * 1000) : spanText(pickedAt * 1000, (pickedAt + bucket) * 1000) }) : t("Bu aralıkta en çok kaynak kullananlar")}
              icon={<ListTree />}
              className="col-span-12"
              bodyClass="p-0"
              right={
                pickedAt !== null && (
                  <Btn small variant="ghost" onClick={() => setPickedAt(null)}>
                    {t("Bütün aralığı göster")}
                  </Btn>
                )
              }
            >
              {used?.length ? <Programs list={used} /> : <Empty>{used ? t("Bu an için program kaydı yok.") : t("Okunuyor…")}</Empty>}
            </Card>
            {small(t("Sıcaklık"), <Thermometer />, [LOAD.cpuTemp, LOAD.gpuTemp], "°C", 20, 100)}
            {small(t("Güç"), <Zap />, [LOAD.cpuPower, LOAD.gpuPower], " W", 0)}
          </>
        )}
        <div className="col-span-12">
          <RecordingSettings onCleared={() => void log.refresh()} />
        </div>
      </div>
    </div>
  );
}
