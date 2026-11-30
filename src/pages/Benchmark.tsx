import { useEffect, useState } from "react";
import { BarChart3, FolderOpen, Play, Square, Timer, Trash2 } from "lucide-react";
import { api, events } from "../lib/api";
import { call, toast, useEvent, usePoll, useSettings } from "../lib/store";
import { fmt, fmtTime } from "../lib/format";
import type { BenchmarkResult, BenchmarkState, BenchmarkSummary } from "../lib/types";
import { FrametimeChart, Legend, LineChart } from "../components/charts";
import { Badge, Btn, Card, Empty, Input, PageHeader, Segmented } from "../components/ui";

const CA = "var(--color-accent)";
const CB = "var(--color-warn)";

type Getter = (r: BenchmarkResult) => number | null | undefined;
const ROWS: { label: string; get: Getter; digits: number; unit: string; higherBetter: boolean }[] = [
  { label: "Ortalama FPS", get: (r) => r.fps?.avg, digits: 1, unit: "", higherBetter: true },
  { label: "%1 Low", get: (r) => r.fps?.low1, digits: 1, unit: "", higherBetter: true },
  { label: "%0.1 Low", get: (r) => r.fps?.low01, digits: 1, unit: "", higherBetter: true },
  { label: "Min FPS", get: (r) => r.fps?.min, digits: 1, unit: "", higherBetter: true },
  { label: "Maks FPS", get: (r) => r.fps?.max, digits: 1, unit: "", higherBetter: true },
  { label: "Kare süresi P50", get: (r) => r.fps?.p50Ms, digits: 2, unit: " ms", higherBetter: false },
  { label: "Kare süresi P95", get: (r) => r.fps?.p95Ms, digits: 2, unit: " ms", higherBetter: false },
  { label: "Kare süresi P99", get: (r) => r.fps?.p99Ms, digits: 2, unit: " ms", higherBetter: false },
  { label: "Kare sayısı", get: (r) => r.fps?.frames, digits: 0, unit: "", higherBetter: true },
  { label: "Ort. CPU kullanımı", get: (r) => r.avgCpu, digits: 1, unit: " %", higherBetter: false },
  { label: "Ort. GPU kullanımı", get: (r) => r.avgGpu, digits: 1, unit: " %", higherBetter: true },
  { label: "Maks CPU sıcaklığı", get: (r) => r.maxCpuTempC, digits: 0, unit: " °C", higherBetter: false },
  { label: "Maks GPU sıcaklığı", get: (r) => r.maxGpuTempC, digits: 0, unit: " °C", higherBetter: false },
  { label: "Ort. GPU gücü", get: (r) => r.avgGpuPowerW, digits: 1, unit: " W", higherBetter: false },
  { label: "Süre", get: (r) => r.durationS, digits: 0, unit: " sn", higherBetter: true },
];

function Compare({ a, b }: { a: BenchmarkResult; b: BenchmarkResult | null }) {
  return (
    <div className="flex flex-col gap-4">
      <Card title={b ? "Yan Yana Karşılaştırma" : "Sonuç"} icon={<BarChart3 />} bodyClass="p-0">
        <table className="w-full text-[13px]">
          <thead className="text-xs font-medium text-dim">
            <tr className="border-b border-line">
              <th className="px-4 py-2 text-left font-medium">Metrik</th>
              <th className="px-2 text-right font-medium" style={{ color: CA }}>
                A · {a.label}
              </th>
              {b && (
                <>
                  <th className="px-2 text-right font-medium" style={{ color: CB }}>
                    B · {b.label}
                  </th>
                  <th className="px-4 text-right font-medium">Fark (B − A)</th>
                </>
              )}
            </tr>
          </thead>
          <tbody>
            {ROWS.map((row) => {
              const va = row.get(a);
              const vb = b ? row.get(b) : null;
              const d = va != null && vb != null && va !== 0 ? ((vb - va) / Math.abs(va)) * 100 : null;
              const good = d == null || Math.abs(d) < 0.5 ? null : d > 0 === row.higherBetter;
              return (
                <tr key={row.label} className="border-b border-line/50 last:border-0">
                  <td className="px-4 py-2 text-dim">{row.label}</td>
                  <td className="num px-2 text-right">{fmt(va, row.digits, row.unit)}</td>
                  {b && (
                    <>
                      <td className="num px-2 text-right">{fmt(vb, row.digits, row.unit)}</td>
                      <td className="num px-4 text-right" style={{ color: good === null ? "var(--color-faint)" : good ? "var(--color-ok)" : "var(--color-hot)" }}>
                        {d == null ? "—" : `${d > 0 ? "+" : ""}${d.toFixed(1)}%`}
                      </td>
                    </>
                  )}
                </tr>
              );
            })}
          </tbody>
        </table>
      </Card>

      <Card
        title="Kare Süreleri"
        bodyClass="flex h-52 flex-col gap-1.5"
        right={<Legend items={[{ color: CA, label: `A · ${a.label}` }, ...(b ? [{ color: CB, label: `B · ${b.label}` }] : [])]} />}
      >
        <FrametimeChart className="flex-1" runs={[{ data: a.frametimes, color: CA }, ...(b ? [{ data: b.frametimes, color: CB }] : [])]} />
      </Card>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Card title="FPS (saniyelik)" bodyClass="flex h-40 flex-col">
          <LineChart
            className="flex-1"
            stretch
            series={[{ data: a.samples.map((s) => s.fps), color: CA, fill: !b }, ...(b ? [{ data: b.samples.map((s) => s.fps), color: CB }] : [])]}
          />
        </Card>
        <Card title="GPU / CPU kullanımı" bodyClass="flex h-40 flex-col" right={<Legend items={[{ color: CA, label: "A GPU" }, ...(b ? [{ color: CB, label: "B GPU" }] : []), { color: "var(--color-dim)", label: "CPU (ince)" }]} />}>
          <LineChart
            className="flex-1"
            stretch
            max={100}
            unit="%"
            series={[
              { data: a.samples.map((s) => s.gpu), color: CA },
              { data: a.samples.map((s) => s.cpu), color: CA, width: 0.75 },
              ...(b
                ? [
                    { data: b.samples.map((s) => s.gpu), color: CB },
                    { data: b.samples.map((s) => s.cpu), color: CB, width: 0.75 },
                  ]
                : []),
            ]}
          />
        </Card>
      </div>
    </div>
  );
}

export default function Benchmark() {
  const [settings, update] = useSettings();
  const state = usePoll<BenchmarkState>(() => api.benchmarkState(), null);
  const list = usePoll<BenchmarkSummary[]>(() => api.listBenchmarks(), null);
  const [label, setLabel] = useState("");
  const [sel, setSel] = useState<string[]>([]);
  const [results, setResults] = useState<Record<string, BenchmarkResult>>({});

  useEvent<BenchmarkState>(events.benchmark, (s) => state.setData(s));
  useEvent<string>(events.benchmarkDone, (id) => {
    toast("Benchmark kaydedildi", "ok");
    void list.refresh();
    void state.refresh();
    setSel((cur) => (cur.length >= 2 ? [cur[0], id] : [...cur, id]));
  });

  // load full results for the selection
  useEffect(() => {
    for (const id of sel) {
      if (results[id]) continue;
      void call(api.getBenchmark(id)).then((r) => {
        if (r) setResults((m) => ({ ...m, [id]: r }));
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sel]);

  const st = state.data;
  const running = st?.running ?? false;
  const seconds = settings?.benchmarkSeconds ?? 30;
  const progress = st && st.totalS > 0 ? Math.min(100, (st.elapsedS / st.totalS) * 100) : 0;

  const toggleSel = (id: string) => setSel((cur) => (cur.includes(id) ? cur.filter((x) => x !== id) : cur.length >= 2 ? [cur[1], id] : [...cur, id]));
  const a = sel[0] ? results[sel[0]] : undefined;
  const b = sel[1] ? results[sel[1]] : undefined;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title="Benchmark"
        sub={`Oyun içi kayıt · kısayol: ${settings?.benchmarkHotkey || "—"}`}
        right={
          <Btn onClick={() => void call(api.openBenchmarkFolder())}>
            <FolderOpen /> JSON/CSV klasörü
          </Btn>
        }
      />
      <div className="grid min-h-0 flex-1 grid-cols-12 gap-4">
        <div className="col-span-12 flex min-h-0 flex-col gap-4 lg:col-span-4">
          <Card title="Kayıt" icon={<Timer />} bodyClass="flex flex-col gap-2.5">
            <div className="flex items-center gap-2">
              <span className="text-[13px] text-dim">Süre</span>
              <Segmented
                value={String(seconds)}
                onChange={(v) => update({ benchmarkSeconds: Number(v) })}
                options={[
                  { value: "30", label: "30 sn" },
                  { value: "60", label: "60 sn" },
                  ...(seconds !== 30 && seconds !== 60 ? [{ value: String(seconds), label: `${seconds} sn` }] : []),
                ]}
              />
            </div>
            <Input placeholder="Etiket (ör. DLSS Kalite + RT Ultra)" value={label} onChange={(e) => setLabel(e.target.value)} disabled={running} />
            {running ? (
              <Btn variant="danger" onClick={() => void call(api.stopBenchmark()).then(() => state.refresh())}>
                <Square /> Durdur
              </Btn>
            ) : (
              <Btn
                variant="primary"
                onClick={() => void call(api.startBenchmark(seconds, label.trim() || `Test ${new Date().toLocaleTimeString("tr-TR")}`)).then(() => state.refresh())}
              >
                <Play /> {seconds} sn benchmark başlat
              </Btn>
            )}
            {running && st && (
              <div>
                <div className="mb-1 flex items-baseline justify-between text-[13px]">
                  <span className="flex items-center gap-1.5 truncate text-accent">
                    <span className="pulse size-1.5 rounded-full bg-hot" /> {st.label || "Kayıt"}
                  </span>
                  <span className="num">
                    {st.elapsedS.toFixed(0)} / {st.totalS.toFixed(0)} sn
                  </span>
                </div>
                <div className="h-1.5 overflow-hidden rounded-full bg-line">
                  <div className="h-full bg-accent" style={{ width: `${progress}%`, transition: "width 0.5s linear" }} />
                </div>
              </div>
            )}
            <div className="text-[11px] leading-snug text-faint">
              FPS ve kare süreleri için gelişmiş sensör köprüsü (ETW) çalışıyor olmalıdır; aksi halde yalnızca kullanım/sıcaklık/güç kaydedilir. İki sonucu seçerek profilleri karşılaştırın.
            </div>
          </Card>

          <Card title={`Sonuçlar (${list.data?.length ?? 0})`} icon={<BarChart3 />} className="min-h-0 flex-1" bodyClass="overflow-auto p-0" right={sel.length > 0 && <Btn small variant="ghost" onClick={() => setSel([])}>Seçimi temizle</Btn>}>
            {list.data?.length ? (
              list.data.map((r) => {
                const idx = sel.indexOf(r.id);
                return (
                  <div
                    key={r.id}
                    onClick={() => toggleSel(r.id)}
                    className={`group flex cursor-pointer items-center gap-2 border-b border-line/60 px-4 py-2 last:border-0 hover:bg-panel2/40 ${idx >= 0 ? "bg-accent/5" : ""}`}
                  >
                    <span
                      className="num flex size-5 shrink-0 items-center justify-center rounded-md border text-[11px]"
                      style={idx >= 0 ? { borderColor: idx === 0 ? CA : CB, color: idx === 0 ? CA : CB } : { borderColor: "var(--color-line2)", color: "transparent" }}
                    >
                      {idx === 0 ? "A" : idx === 1 ? "B" : "·"}
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[13px] font-medium">{r.label}</span>
                        {r.game && <Badge>{r.game}</Badge>}
                      </div>
                      <div className="num text-[11px] text-faint">
                        {fmtTime(r.createdAt)} · {r.durationS.toFixed(0)} sn
                      </div>
                    </div>
                    <div className="num shrink-0 text-right">
                      <div className="text-sm text-accent">{fmt(r.fps?.avg, 1)}</div>
                      <div className="text-[11px] text-warn">{r.fps ? `%1 ${r.fps.low1.toFixed(1)}` : "FPS yok"}</div>
                    </div>
                    <Btn
                      small
                      variant="ghost"
                      className="opacity-0 group-hover:opacity-100"
                      onClick={async (e) => {
                        e.stopPropagation();
                        if (!window.confirm(`“${r.label}” sonucu silinsin mi?`)) return;
                        await call(api.deleteBenchmark(r.id));
                        setSel((cur) => cur.filter((x) => x !== r.id));
                        void list.refresh();
                      }}
                    >
                      <Trash2 />
                    </Btn>
                  </div>
                );
              })
            ) : (
              <Empty>{list.error ?? "Henüz benchmark kaydı yok."}</Empty>
            )}
          </Card>
        </div>

        <div className="col-span-12 min-h-0 overflow-auto pr-1 lg:col-span-8">
          {a ? <Compare a={a} b={b ?? null} /> : <Empty>{sel.length ? "Sonuç yükleniyor…" : "Görüntülemek için bir sonuç, karşılaştırmak için iki sonuç seçin."}</Empty>}
        </div>
      </div>
    </div>
  );
}
