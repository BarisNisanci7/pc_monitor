import { useEffect, useState } from "react";
import { FileSpreadsheet, History, Trash2 } from "lucide-react";
import { api, events } from "../lib/api";
import { call, useEvent, usePoll } from "../lib/store";
import { DASH, fmt, fmtTime, fmtUnit, tempColor } from "../lib/format";
import { stats } from "../lib/chartMath";
import { minuteTime } from "../lib/chartTime";
import { saveExcel } from "../lib/excel";
import { t, tb } from "../lib/i18n";
import type { GameSession, GameSessionSummary } from "../lib/types";
import { C_CPU, C_GPU, C_RAM, Legend, LineChart } from "../components/charts";
import type { Series } from "../components/charts";
import { Badge, Btn, Card, Empty, Notice, PageHeader, Select, Stat } from "../components/ui";

const ALL = "*";

function duration(s: number): string {
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? t("{h} sa {m} dk", { h, m }) : t("{m} dk", { m });
}

/** Small differences are the map and the menu, not the computer (same rule as the notification). */
function notable(s: GameSessionSummary): number | null {
  const d = s.fpsDelta;
  if (d == null || s.usualFps == null || Math.abs(d) < 5 || Math.abs(d) < s.usualFps * 0.1) return null;
  return d;
}

function Delta({ s }: { s: GameSessionSummary }) {
  const d = notable(s);
  if (d == null) return null;
  return <Badge tone={d < 0 ? "warn" : "ok"}>{`${d > 0 ? "+" : ""}${d.toFixed(0)} FPS`}</Badge>;
}

function Throttle({ s }: { s: GameSessionSummary }) {
  const l = s.limited;
  if (!l) return <p className="text-xs text-dim">{t("İşlemci limitleri okunamadı; sensör köprüsü gerekir.")}</p>;
  const parts = [
    { n: l.thermal, label: t("sıcaklık") },
    { n: l.power, label: t("güç limiti") },
    { n: l.current, label: t("akım limiti") },
  ].filter((p) => p.n > 0);
  if (!parts.length) return <p className="text-xs text-dim">{t("İşlemci bu oturumda hiç kısılmadı.")}</p>;
  return (
    <ul className="flex flex-col gap-1 text-[13px]">
      {parts.map((p) => (
        <li key={p.label} className="flex gap-2">
          <span className="text-dim">{p.label}</span>
          <span className="num ml-auto">
            {p.n < 60 ? t("{n} sn", { n: p.n }) : duration(p.n)} · {t("%{p}", { p: Math.min(100, Math.max(1, Math.round((p.n / Math.max(1, s.playedS)) * 100))) })}
          </span>
        </li>
      ))}
    </ul>
  );
}

/** What limited the frame rate, and what that means for the player. */
function Reason({ s }: { s: GameSessionSummary }) {
  const b = s.bound;
  if (!b) return null;
  const hot = !!s.limited && s.limited.thermal >= s.playedS * 0.1;
  const [title, text] =
    b.by === "gpu"
      ? [t("Ekran kartı tam yükte çalıştı, işlemci yetişti."), t("Olması gereken bu. Daha yüksek FPS için grafik ayarlarını ya da çözünürlüğü düşürün.")]
      : b.by === "cap"
        ? [t("FPS {n} değerinde sabit kaldı.", { n: b.fps }), t("V-Sync ya da oyunda veya sürücüde bir FPS sınırı açık. Bilgisayarda pay vardı.")]
        : b.by === "mixed"
          ? [t("Bazen ekran kartı, bazen işlemci sınırladı."), t("Sahneye göre değişti; öne çıkan tek bir neden yok.")]
          : hot
            ? [t("İşlemci ısınıp yavaşladı ve FPS'i sınırladı."), t("Daha hızlı bir fan profili ya da fan ve toz temizliği yardımcı olabilir.")]
            : [t("FPS'i işlemci ya da oyunun kendisi sınırladı."), t("Ekran kartında pay vardı, bu yüzden çözünürlüğü düşürmek FPS'i pek artırmaz. Kalabalık, gölge ve görüş mesafesi ayarları işlemciyi rahatlatır.")];
  return (
    <Notice tone={b.by === "cpu" && hot ? "warn" : "accent"}>
      <span className="font-semibold text-text">{title}</span> <span className="text-dim">{text}</span>
    </Notice>
  );
}

function Detail({ s, full }: { s: GameSessionSummary; full: GameSession | null }) {
  const series = full?.series ?? [];
  const time = minuteTime(series.length);
  const fps: Series = { label: "FPS", data: series.map((p) => p.fps), color: "var(--color-accent)", fill: true };
  const load: Series[] = [
    { label: "CPU", data: series.map((p) => p.cpu), color: C_CPU, fill: true },
    { label: "GPU", data: series.map((p) => p.gpu), color: C_GPU, fill: true },
    { label: "RAM", data: series.map((p) => p.ram), color: C_RAM },
  ];
  const temps: Series[] = [
    { label: "CPU", data: series.map((p) => p.cpuTempC), color: C_CPU },
    { label: "GPU", data: series.map((p) => p.gpuTempC), color: C_GPU },
  ];
  // Sessions from before 0.7 have no load per minute.
  const loaded = load.some((s) => s.data.some((v) => v != null));
  const average = (list: Series[], unit: string) => <Legend items={list.map((s) => ({ color: s.color, label: s.label, value: t("ort. {avg}", { avg: fmtUnit(stats(s.data).avg, 0, unit) }) }))} />;
  const d = notable(s);
  return (
    <div className="flex flex-col gap-4">
      <Reason s={s} />
      <Card title={s.game} icon={<History />} right={<span className="num text-xs text-faint">{fmtTime(s.startedAt)}</span>}>
        <div className="grid grid-cols-2 gap-x-6 gap-y-4 xl:grid-cols-4">
          <Stat label={t("Oynama süresi")} value={duration(s.playedS)} />
          <Stat label={t("Ortalama FPS")} value={fmt(s.fps?.avg, 0)} color="var(--color-accent)" />
          <Stat label={t("%1 Low")} value={fmt(s.fps?.low1, 0)} />
          <Stat label={t("Önceki ortalama")} value={fmt(s.usualFps, 0)} unit={s.usualFps != null ? "FPS" : undefined} />
          <Stat label={t("En yüksek CPU sıcaklığı")} value={fmt(s.maxCpuTempC, 0)} unit={s.maxCpuTempC != null ? "°C" : undefined} color={tempColor(s.maxCpuTempC)} />
          <Stat label={t("En yüksek GPU sıcaklığı")} value={fmt(s.maxGpuTempC, 0)} unit={s.maxGpuTempC != null ? "°C" : undefined} color={tempColor(s.maxGpuTempC)} />
          <Stat label={t("Ort. CPU / GPU kullanımı")} value={`${fmt(s.avgCpu, 0)} / ${fmt(s.avgGpu, 0)}`} unit="%" />
          <Stat label={t("Ort. CPU / GPU gücü")} value={`${fmt(s.avgCpuPowerW, 0)} / ${fmt(s.avgGpuPowerW, 0)}`} unit="W" />
        </div>
        {d != null && (
          <p className="mt-4 text-[13px]" style={{ color: d < 0 ? "var(--color-warn)" : "var(--color-ok)" }}>
            {d < 0 ? t("Önceki oturumlardan {n} FPS düşük.", { n: (-d).toFixed(0) }) : t("Önceki oturumlardan {n} FPS yüksek.", { n: d.toFixed(0) })}
          </p>
        )}
        {s.fps && s.skippedS === null && <p className="mt-4 text-xs text-dim">{t("Bu kayıt eski sürümden: menüler ve yükleme ekranları da FPS'e dahil.")}</p>}
        {s.fps && (s.skippedS ?? 0) >= 60 && (
          <p className="mt-4 text-xs text-dim">{t("Menü ve yükleme ekranlarında geçen {time} FPS'e katılmadı.", { time: duration(s.skippedS ?? 0) })}</p>
        )}
        {!s.fps && <p className="mt-4 text-xs text-dim">{t("FPS ölçülemedi; bunun için sensör köprüsünün yönetici olarak çalışması gerekir.")}</p>}
      </Card>
      {series.length > 1 && (
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
          {loaded && (
            <Card title={t("Yük")} className="xl:col-span-2" right={average(load, "%")}>
              <LineChart className="h-44" max={100} unit="%" time={time} series={load} />
            </Card>
          )}
          <Card title="FPS" right={s.fps && average([fps], "")}>
            <LineChart className="h-40" time={time} series={[fps]} />
          </Card>
          <Card title={t("Sıcaklık")} right={average(temps, "°C")}>
            <LineChart className="h-40" min={20} max={100} unit="°C" time={time} series={temps} />
          </Card>
        </div>
      )}
      <Card title={t("İşlemci kısılması")}>
        <Throttle s={s} />
      </Card>
    </div>
  );
}

export default function Sessions() {
  const list = usePoll<GameSessionSummary[]>(() => api.listSessions(), null);
  const [game, setGame] = useState(ALL);
  const [sel, setSel] = useState<string | null>(null);
  const [full, setFull] = useState<GameSession | null>(null);
  useEvent<void>(events.sessions, () => void list.refresh());

  const all = list.data ?? [];
  const games = [...new Map(all.map((s) => [s.gameId, s.game])).entries()];
  const shown = all.filter((s) => game === ALL || s.gameId === game);
  const cur = shown.find((s) => s.id === sel) ?? shown[0] ?? null;
  const id = cur?.id;
  const total = shown.reduce((n, s) => n + s.playedS, 0);

  useEffect(() => {
    setFull(null);
    if (!id) return;
    let alive = true;
    void call(api.getSession(id)).then((r) => {
      if (alive && r) setFull(r);
    });
    return () => {
      alive = false;
    };
  }, [id]);

  const remove = async (s: GameSessionSummary) => {
    if (!window.confirm(t("“{label}” oturumu silinsin mi?", { label: `${s.game} · ${fmtTime(s.startedAt)}` }))) return;
    await call(api.deleteSession(s.id));
    void list.refresh();
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Oyun Geçmişi")}
        sub={t("Oyun kapanınca kendiliğinden kaydedilen özetler")}
        right={
          <>
            {games.length > 1 && <Select className="w-52" value={game} onChange={setGame} options={[{ value: ALL, label: t("Tüm oyunlar") }, ...games.map(([value, label]) => ({ value, label }))]} />}
            {all.length > 0 && (
              <Btn onClick={() => void saveExcel(t("oyun-gecmisi"), (path) => api.exportSessions(path, game === ALL ? null : game))} title={t("Listedeki oturumları ve dakikalık değerlerini bir Excel dosyasına yazar")}>
                <FileSpreadsheet /> {t("Excel'e aktar")}
              </Btn>
            )}
          </>
        }
      />
      {!all.length ? (
        <Empty>{list.error ? tb(list.error) : list.data ? t("Henüz kayıt yok. En az 2 dakika oynadığınız her oyun, kapandığında burada görünür.") : t("Okunuyor…")}</Empty>
      ) : (
        <div className="grid min-h-0 flex-1 grid-cols-12 gap-4 overflow-auto lg:overflow-hidden">
          <Card title={t("Oturumlar")} className="col-span-12 lg:col-span-4" bodyClass="overflow-auto p-0" right={<span className="num text-xs text-faint">{t("toplam {time}", { time: duration(total) })}</span>}>
            {shown.map((s) => (
              <div
                key={s.id}
                onClick={() => setSel(s.id)}
                className={`group flex cursor-pointer items-center gap-2 border-b border-line/60 px-4 py-2 last:border-0 hover:bg-panel2/40 ${s.id === id ? "bg-accent/8" : ""}`}
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[13px] font-medium">{s.game}</span>
                    <Delta s={s} />
                  </div>
                  <div className="num text-[11px] text-faint">
                    {fmtTime(s.startedAt)} · {duration(s.playedS)}
                  </div>
                </div>
                <span className="num shrink-0 text-sm text-accent">{s.fps ? s.fps.avg.toFixed(0) : DASH}</span>
                <Btn
                  small
                  variant="ghost"
                  className="opacity-0 focus:opacity-100 group-hover:opacity-100"
                  title={t("Sil")}
                  onClick={(e) => {
                    e.stopPropagation();
                    void remove(s);
                  }}
                >
                  <Trash2 />
                </Btn>
              </div>
            ))}
          </Card>
          <div className="col-span-12 min-h-0 pr-1 lg:col-span-8 lg:overflow-auto">{cur && <Detail s={cur} full={full?.id === cur.id ? full : null} />}</div>
        </div>
      )}
    </div>
  );
}
