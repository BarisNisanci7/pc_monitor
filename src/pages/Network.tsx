import { useMemo, useRef, useState } from "react";
import { ArrowLeftRight, Ban, Gamepad2, Gauge, Play, Search, Sparkles, Trash2, Wifi } from "lucide-react";
import { api } from "../lib/api";
import { call, usePoll, useSettings } from "../lib/store";
import { DASH, fmtTime } from "../lib/format";
import { t, tb } from "../lib/i18n";
import type { BridgeState, NetApp, NetConn, NetRule, NetSnapshot, NetView, NewAppsView, WifiInfo } from "../lib/types";
import { NetworkCard, fmtRate } from "../components/NetworkCard";
import { Badge, Btn, Card, Empty, Field, Input, Modal, Notice, PageHeader, Stat, Toggle, cx } from "../components/ui";

const fmtBytes = (b: number) => (b >= 1e9 ? (b / 1e9).toFixed(2) + " GB" : b >= 1e6 ? (b / 1e6).toFixed(1) + " MB" : (b / 1e3).toFixed(0) + " KB");
const fmtKbps = (k: number) => (k >= 1000 ? `${+(k / 1000).toFixed(1)} Mbit/s` : `${k} kbit/s`);
const fmtEndpoint = (c: NetConn) => (c.addr.includes(":") ? `[${c.addr}]:${c.port}` : `${c.addr}:${c.port}`);
const PROTECTED = ["pc-monitor.exe", "pcmbridge.exe", "svchost.exe", "lsass.exe", "services.exe", "wininit.exe", "csrss.exe"];
const ruleable = (name: string) => name.toLowerCase().endsWith(".exe") && !PROTECTED.includes(name.toLowerCase());
/** So many that the speed below the list still shows without scrolling. */
const FIRST_APPS = 10;
const PRESETS = [512, 1000, 2000, 5000, 10000, 20000];

function signalColor(pct: number | null): string {
  if (pct == null) return "var(--color-faint)";
  if (pct < 40) return "var(--color-hot)";
  if (pct < 65) return "var(--color-warn)";
  return "var(--color-ok)";
}

function WifiCard({ w }: { w: WifiInfo }) {
  const [settings, update] = useSettings();
  const details = settings?.wifiDetails ?? false;
  return (
    <Card title={t("Kablosuz bağlantı")} icon={<Wifi />} bodyClass="flex flex-col gap-3">
      <div className="grid grid-cols-2 gap-3">
        <Stat label={t("Sinyal")} value={w.signal ?? DASH} unit={w.signal != null ? "%" : undefined} color={signalColor(w.signal)} />
        <Stat label="RSSI" value={w.rssiDbm ?? DASH} unit={w.rssiDbm != null ? "dBm" : undefined} />
        <Stat label={t("Bant / kanal")} value={w.band ?? DASH} unit={w.channel != null ? t("kanal {n}", { n: w.channel }) : undefined} />
        {details && <Stat label={t("Ağ adı")} value={w.ssid ?? DASH} />}
      </div>
      <div className="num flex flex-wrap gap-x-4 gap-y-1 text-xs text-dim">
        <span className="truncate">{w.adapter}</span>
        {w.standard && <span>{w.standard}</span>}
        {w.rxMbps != null && <span>{t("Alma {rx} / gönderme {tx} Mbit/s", { rx: Math.round(w.rxMbps), tx: Math.round(w.txMbps ?? 0) })}</span>}
      </div>
      {w.locationBlocked && (
        <p className="text-[11px] leading-snug text-faint">
          {t("Windows ağ adını ve Wi-Fi standardını yalnızca konum izni açıkken verir (Ayarlar › Gizlilik › Konum › Masaüstü uygulamalarının konumunuza erişmesine izin ver). Sinyal, bant ve kanal izin olmadan da görünür.")}
        </p>
      )}
      <div className="flex items-center gap-3">
        <Btn small variant="ghost" disabled={!settings} onClick={() => update({ wifiDetails: !details })}>
          {details ? t("Ağ adını gizle") : t("Ağ adını göster")}
        </Btn>
        {!details && (
          <span className="text-[11px] leading-snug text-faint">
            {t("Ağ adını okumak için Windows konum izni ister. Uygulama konumunuza bakmaz.")}
          </span>
        )}
      </div>
    </Card>
  );
}

function GameServerCard({ snap, view }: { snap: NetSnapshot | null; view: NetView | null }) {
  const g = snap?.game;
  // Nothing to show most of the time: then one line instead of an empty card.
  if (!g)
    return (
      <Card className="flex-1" bodyClass="flex flex-1 items-center gap-2.5 px-4 py-3 text-xs text-dim">
        <Gamepad2 className="size-4 shrink-0 text-faint" />
        <p className="leading-snug">
          <span className="font-medium text-text">{t("Oyun sunucusu")}:</span>{" "}
          {!view?.running || !view.available
            ? t("Oyunun bağlandığı sunucu, sensör köprüsü yönetici olarak çalışırken bir oyun oturumu sırasında burada görünür.")
            : t("Şu an çalışan bir oyun yok.")}
        </p>
      </Card>
    );
  return (
    <Card title={t("Oyun sunucusu")} icon={<Gamepad2 />} className="flex-1" bodyClass="flex flex-col gap-3">
      <div className="grid grid-cols-2 gap-3">
        <Stat label={t("Ping")} value={g.pingMs ?? DASH} unit={g.pingMs != null ? "ms" : undefined} color={g.pingMs == null ? undefined : g.pingMs >= 100 ? "var(--color-hot)" : g.pingMs >= 50 ? "var(--color-warn)" : "var(--color-ok)"} />
        <Stat label={t("Trafik")} value={`↓${fmtRate(g.rxBps)}`} unit={`↑${fmtRate(g.txBps)}`} />
      </div>
      <div className="num text-xs text-dim">
        {g.game} · {g.process} · {g.proto.toUpperCase()} {g.remote}:{g.port}
      </div>
      {g.pingMs == null && <p className="text-[11px] leading-snug text-faint">{t("Bu sunucu ping isteklerine yanıt vermiyor; birçok oyun sunucusu bunu kapatır.")}</p>}
    </Card>
  );
}

/**
 * The rows in the given order, except while `held` (pointer over the list): then every row keeps
 * its place, so the one being aimed at does not move. New rows join at the end.
 */
function useHeldOrder<T>(rows: T[], keyOf: (row: T) => string, held: boolean): T[] {
  const order = useRef<string[]>([]);
  let out = rows;
  if (held) {
    const at = new Map(order.current.map((k, i) => [k, i]));
    const place = (row: T) => at.get(keyOf(row)) ?? Infinity;
    out = [...rows].sort((a, b) => {
      const [x, y] = [place(a), place(b)];
      return x === y ? 0 : x - y;
    });
  }
  order.current = out.map(keyOf);
  return out;
}

function RuleModal({ app, path, rule, onClose }: { app: string; path: string; rule: NetRule | undefined; onClose: () => void }) {
  const [settings, update] = useSettings();
  const [limit, setLimit] = useState(rule?.uploadKbps != null);
  const [kbps, setKbps] = useState(rule?.uploadKbps ?? 2000);
  const [blocked, setBlocked] = useState(rule?.blocked ?? false);
  const [inGame, setInGame] = useState(rule?.inGameOnly ?? false);
  const fullPath = rule?.path || path;
  if (!settings) return null;

  const others = settings.netRules.filter((r) => r.app.toLowerCase() !== app.toLowerCase());
  const save = () => {
    const next: NetRule = { app, path: fullPath, uploadKbps: limit ? Math.round(kbps) : null, blocked: blocked && !!fullPath, inGameOnly: inGame };
    update({ netRules: next.uploadKbps == null && !next.blocked ? others : [...others, next] });
    onClose();
  };

  return (
    <Modal title={t("Ağ kuralı — {name}", { name: app })} onClose={onClose}>
      <Toggle
        checked={limit}
        onChange={setLimit}
        label={t("Yükleme hızını sınırla")}
        hint={t("Windows QoS ilkesiyle bu uygulamanın gönderdiği veri sınırlanır. İndirme hızı Windows araçlarıyla sınırlanamaz.")}
      />
      {limit && (
        <div className="mb-2 ml-12 flex flex-wrap items-center gap-2">
          {PRESETS.map((p) => (
            <Btn key={p} small variant={kbps === p ? "primary" : "default"} onClick={() => setKbps(p)}>
              {fmtKbps(p)}
            </Btn>
          ))}
          <Input
            type="number"
            className="h-7 w-24 text-xs"
            min={64}
            max={1000000}
            value={kbps}
            onChange={(e) => setKbps(Math.max(64, Math.min(1000000, Number(e.target.value) || 64)))}
          />
          <span className="text-xs text-faint">kbit/s</span>
        </div>
      )}
      <Toggle
        checked={blocked && !!fullPath}
        onChange={setBlocked}
        disabled={!fullPath}
        label={t("İnternet erişimini kes")}
        hint={fullPath ? t("Bu uygulamanın giden bağlantıları Windows'un ağ filtresiyle engellenir. Filtre geçicidir, köprü kapanınca kalkar.") : t("Bu uygulamanın dosya yolu bilinmiyor; önce çalışırken trafik listesinden seçin.")}
      />
      <Toggle checked={inGame} onChange={setInGame} label={t("Yalnızca oyun oynarken")} hint={t("Kural oyun modu oturumu başlayınca uygulanır, oyun kapanınca kaldırılır.")} />
      {fullPath && <div className="mt-1 truncate text-[11px] text-faint" title={fullPath}>{fullPath}</div>}
      <div className="mt-4 flex justify-end gap-2">
        {rule && (
          <Btn
            variant="danger"
            className="mr-auto"
            onClick={() => {
              update({ netRules: others });
              onClose();
            }}
          >
            <Trash2 /> {t("Kuralı kaldır")}
          </Btn>
        )}
        <Btn variant="ghost" onClick={onClose}>
          {t("Vazgeç")}
        </Btn>
        <Btn variant="primary" onClick={save}>
          {t("Kaydet")}
        </Btn>
      </div>
    </Modal>
  );
}

function RuleBadges({ rule }: { rule: NetRule | undefined }) {
  if (!rule) return null;
  return (
    <span className="flex shrink-0 items-center gap-1">
      {rule.uploadKbps != null && <Badge tone="warn">↑ {fmtKbps(rule.uploadKbps)}</Badge>}
      {rule.blocked && <Badge tone="hot">{t("İnternet kapalı")}</Badge>}
      {rule.inGameOnly && <Badge>{t("oyunda")}</Badge>}
    </span>
  );
}

/** Programs that went on the internet for the first time lately. */
function NewAppsCard({ onRule }: { onRule: (app: string, path: string) => void }) {
  const view = usePoll<NewAppsView>(() => api.getNewApps(), 5000);
  const v = view.data;
  if (!v) return null;
  const dismiss = async (name: string | null) => {
    await call(api.dismissNewApps(name));
    void view.refresh();
  };
  return (
    <Card
      title={t("İnternete ilk kez çıkanlar")}
      icon={<Sparkles />}
      bodyClass="flex flex-col gap-2"
      right={
        v.apps.length > 1 && (
          <Btn small variant="ghost" onClick={() => void dismiss(null)}>
            {t("Tümünü tanıyorum")}
          </Btn>
        )
      }
    >
      {v.apps.length > 0 && (
        <div className="flex flex-col divide-y divide-line/60">
          {v.apps.map((a) => (
            <div key={`${a.name}|${a.at}`} className="flex items-center gap-3 py-2 text-[13px]">
              <div className="min-w-0 flex-1">
                <div className="truncate font-medium">{a.name}</div>
                <div className="truncate text-[11px] text-faint" title={a.path ?? undefined}>
                  {[fmtTime(a.at), a.remote, a.path].filter(Boolean).join(" · ")}
                </div>
              </div>
              {ruleable(a.name) && (
                <Btn small onClick={() => onRule(a.name, a.path ?? "")}>
                  {t("Kural ekle")}
                </Btn>
              )}
              <Btn small variant="ghost" onClick={() => void dismiss(a.name)}>
                {t("Tanıyorum")}
              </Btn>
            </div>
          ))}
        </div>
      )}
      <p className="text-[11px] leading-snug text-faint">
        {v.learningUntil === 0
          ? t("Bilgisayarınızdaki uygulamalar, ağ trafiği görülünce öğrenilmeye başlanacak.")
          : v.learningUntil != null
            ? t("Uygulamalarınız öğreniliyor. {date} tarihinden sonra internete ilk kez çıkanlar burada listelenir ve bildirilir.", { date: fmtTime(v.learningUntil) })
            : v.apps.length === 0
              ? t("Son iki haftada yeni bir uygulama internete çıkmadı.")
              : t("Son iki haftanın listesi. “Tanıyorum” yalnızca listeden kaldırır, bir şeyi engellemez ya da izin vermez.")}
      </p>
    </Card>
  );
}

/** Every remote address the apps talk to, one row per app + address + port. */
function ConnectionsCard({ apps }: { apps: NetApp[] }) {
  const [query, setQuery] = useState("");
  const [showAll, setShowAll] = useState(false);
  const { rows, hidden } = useMemo(() => {
    const by = new Map<string, NetConn & { key: string; app: string }>();
    let hidden = 0;
    for (const a of apps) {
      hidden += Math.max(0, a.connsTotal - a.conns.length);
      for (const c of a.conns) {
        const key = `${a.name.toLowerCase()}|${c.proto}|${c.addr}|${c.port}`;
        const cur = by.get(key);
        by.set(
          key,
          cur
            ? { ...cur, host: cur.host ?? c.host, rxBps: cur.rxBps + c.rxBps, txBps: cur.txBps + c.txBps, rxTotal: cur.rxTotal + c.rxTotal, txTotal: cur.txTotal + c.txTotal }
            : { ...c, key, app: a.name },
        );
      }
    }
    // By total rather than current speed, so rows do not jump around every second.
    const rows = [...by.values()].sort((a, b) => b.rxTotal + b.txTotal - (a.rxTotal + a.txTotal) || a.key.localeCompare(b.key));
    return { rows, hidden };
  }, [apps]);
  const [held, setHeld] = useState(false);
  const ordered = useHeldOrder(rows, (c) => c.key, held);
  const q = query.trim().toLowerCase();
  const found = ordered.filter((c) => !q || `${c.app} ${c.proto} ${c.host ?? ""}:${c.port} ${fmtEndpoint(c)}`.toLowerCase().includes(q));
  const shown = showAll ? found : found.slice(0, 15);

  return (
    <Card
      title={t("Bağlantılar")}
      icon={<ArrowLeftRight />}
      bodyClass="flex flex-col p-0"
      right={
        <div className="relative">
          <Search className="pointer-events-none absolute left-2 top-1/2 size-3.5 -translate-y-1/2 text-faint" />
          <Input className="h-7 w-48 pl-7 text-xs" placeholder={t("Uygulama, ad, adres, port…")} value={query} onChange={(e) => setQuery(e.target.value)} />
        </div>
      }
    >
      {!found.length ? (
        <Empty>{q ? t("Eşleşen bağlantı yok") : t("Son bir dakikada bağlantı görülmedi")}</Empty>
      ) : (
        <table className="w-full table-fixed text-[13px]" onMouseEnter={() => setHeld(true)} onMouseLeave={() => setHeld(false)}>
          <thead>
            <tr className="border-b border-line text-left text-[11px] text-faint">
              <th className="w-[20%] px-4 py-2 font-medium">{t("Uygulama")}</th>
              <th className="px-2 py-2 font-medium">{t("Uzak adres")}</th>
              <th className="w-[13%] px-2 py-2 text-right font-medium">{t("İndirme")}</th>
              <th className="w-[13%] px-2 py-2 text-right font-medium">{t("Yükleme")}</th>
              <th className="hidden w-[18%] px-4 py-2 text-right font-medium lg:table-cell">{t("Toplam")}</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((c) => (
              <tr key={c.key} className="border-b border-line/50 last:border-0 hover:bg-panel2/50">
                <td className="truncate px-4 py-1.5 font-medium" title={c.app}>
                  {c.app}
                </td>
                <td className="px-2 py-1.5">
                  <div className="flex items-center gap-2">
                    <span className="w-7 shrink-0 text-[11px] text-faint">{c.proto.toUpperCase()}</span>
                    <div className="min-w-0 select-text">
                      {c.host && (
                        <div className="truncate" title={c.host}>
                          {c.host}
                        </div>
                      )}
                      <div className={cx("num truncate", c.host ? "text-[11px] text-faint" : "text-xs text-dim")} title={fmtEndpoint(c)}>
                        {fmtEndpoint(c)}
                      </div>
                    </div>
                    {!c.public && <Badge>{t("yerel ağ")}</Badge>}
                  </div>
                </td>
                <td className={cx("num px-2 py-1.5 text-right", c.rxBps > 0 ? "text-accent" : "text-faint")}>{fmtRate(c.rxBps)}</td>
                <td className="num px-2 py-1.5 text-right" style={{ color: c.txBps > 0 ? "var(--color-violet)" : "var(--color-faint)" }}>
                  {fmtRate(c.txBps)}
                </td>
                <td className="num hidden px-4 py-1.5 text-right text-dim lg:table-cell">
                  ↓{fmtBytes(c.rxTotal)} ↑{fmtBytes(c.txTotal)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {found.length > 15 && (
        <button className="cursor-pointer border-t border-line/60 py-2 text-xs text-dim hover:text-text" onClick={() => setShowAll(!showAll)}>
          {showAll ? t("Daha az göster") : t("Tümünü göster ({n})", { n: found.length })}
        </button>
      )}
      <p className="border-t border-line/60 px-4 py-2 text-[11px] leading-snug text-faint">
        {t("Son bir dakikada veri alıp gönderen bağlantılar, en çok veri aktarandan başlayarak. Açık olup hiç veri aktarmayanlar görünmez. Alan adları Windows'un DNS kayıtlarından gelir; kendi şifreli DNS'ini kullanan uygulamalarda yalnızca adres görünür, aynı sunucuyu paylaşan sitelerde ad farklı olabilir.")}
        {hidden > 0 && <> {t("{n} bağlantı daha var; uygulama başına en yoğun olanlar listelenir.", { n: hidden })}</>}
      </p>
    </Card>
  );
}

export default function Network() {
  const [settings] = useSettings();
  const { data: bridge, refresh } = usePoll<BridgeState>(() => api.bridgeStatus(), 3000);
  const snap = usePoll<NetSnapshot>(() => api.getNetwork(), 2000);
  const view = usePoll<NetView>(() => api.getNetApps(), 1000);
  const [query, setQuery] = useState("");
  const [editing, setEditing] = useState<{ app: string; path: string } | null>(null);
  const [showAll, setShowAll] = useState(false);
  const rules = settings?.netRules ?? [];
  const ruleFor = (name: string) => rules.find((r) => r.app.toLowerCase() === name.toLowerCase());

  // One row per program: a browser's many processes add up.
  const all = useMemo(() => {
    const by = new Map<string, NetApp & { pids: number }>();
    for (const a of view.data?.apps ?? []) {
      const k = a.name.toLowerCase();
      const cur = by.get(k);
      if (!cur) by.set(k, { ...a, pids: 1 });
      else {
        const busier = a.rxBps + a.txBps > cur.rxBps + cur.txBps;
        by.set(k, {
          ...cur,
          path: cur.path ?? a.path,
          rxBps: cur.rxBps + a.rxBps,
          txBps: cur.txBps + a.txBps,
          rxTotal: cur.rxTotal + a.rxTotal,
          txTotal: cur.txTotal + a.txTotal,
          connections: cur.connections + a.connections,
          remote: busier ? a.remote : cur.remote,
          remoteHost: busier ? a.remoteHost : cur.remoteHost,
          remotePort: busier ? a.remotePort : cur.remotePort,
          proto: busier ? a.proto : cur.proto,
          pids: cur.pids + 1,
        });
      }
    }
    // By total rather than current speed, so rows do not jump around every second.
    return [...by.values()].sort((a, b) => b.rxTotal + b.txTotal - (a.rxTotal + a.txTotal) || a.name.localeCompare(b.name));
  }, [view.data]);
  const [held, setHeld] = useState(false);
  const ordered = useHeldOrder(all, (a) => a.name.toLowerCase(), held);
  const q = query.trim().toLowerCase();
  const apps = ordered.filter((a) => !q || a.name.toLowerCase().includes(q) || (a.remote ?? "").includes(q) || (a.remoteHost ?? "").toLowerCase().includes(q));
  const shown = showAll ? apps : apps.slice(0, FIRST_APPS);
  const running = bridge?.status === "running";
  const status = view.data?.rules;
  const wifi = snap.data?.wifi;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Ağ")}
        sub={t("Bağlantı, uygulama başına trafik ve ağ kuralları")}
        right={
          !running && (
            <Btn variant="primary" disabled={bridge?.status === "starting"} onClick={() => void call(api.bridgeStart(settings?.bridgeElevated ?? true)).then(refresh)}>
              <Play /> {bridge?.status === "starting" ? t("Başlatılıyor…") : t("Sensör köprüsünü başlat")}
            </Btn>
          )
        }
      />
      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0">
        <Card
          title={t("Uygulamalar")}
          icon={<Gauge />}
          bodyClass="flex flex-col p-0"
          right={
            <div className="relative">
              <Search className="pointer-events-none absolute left-2 top-1/2 size-3.5 -translate-y-1/2 text-faint" />
              <Input className="h-7 w-48 pl-7 text-xs" placeholder={t("Ara…")} value={query} onChange={(e) => setQuery(e.target.value)} />
            </div>
          }
        >
          {!view.data?.running ? (
            <Empty>{t("Uygulama başına trafik, sensör köprüsü yönetici olarak çalışırken görünür. Köprüyü başlatın; Windows UAC onayı sorulur.")}</Empty>
          ) : !view.data.available ? (
            <Empty>{view.data.error ? tb(view.data.error) : t("Ağ izleme başlatılamadı.")}</Empty>
          ) : !apps.length ? (
            <Empty>{query ? t("Eşleşen uygulama yok") : t("Henüz ağ trafiği görülmedi…")}</Empty>
          ) : (
            <>
              <table className="w-full table-fixed text-[13px]" onMouseEnter={() => setHeld(true)} onMouseLeave={() => setHeld(false)}>
                <thead>
                  <tr className="border-b border-line text-left text-[11px] text-faint">
                    <th className="px-4 py-2 font-medium">{t("Uygulama")}</th>
                    <th className="w-[13%] px-2 py-2 text-right font-medium">{t("İndirme")}</th>
                    <th className="w-[13%] px-2 py-2 text-right font-medium">{t("Yükleme")}</th>
                    <th className="hidden w-[17%] px-2 py-2 text-right font-medium lg:table-cell">{t("Toplam")}</th>
                    <th className="hidden w-[20%] px-2 py-2 font-medium md:table-cell">{t("Uzak adres")}</th>
                    <th className="w-28 px-4 py-2" />
                  </tr>
                </thead>
                <tbody>
                  {shown.map((a) => {
                    const rule = ruleFor(a.name);
                    return (
                      <tr key={a.name} className="group border-b border-line/50 last:border-0 hover:bg-panel2/50">
                        <td className="px-4 py-1.5">
                          <div className="flex items-center gap-2">
                            <span className="min-w-0 truncate font-medium" title={a.path ?? a.name}>
                              {a.name}
                            </span>
                            {a.pids > 1 && <span className="shrink-0 text-[11px] text-faint">×{a.pids}</span>}
                            <RuleBadges rule={rule} />
                          </div>
                        </td>
                        <td className={cx("num px-2 py-1.5 text-right", a.rxBps > 0 ? "text-accent" : "text-faint")}>{fmtRate(a.rxBps)}</td>
                        <td className="num px-2 py-1.5 text-right" style={{ color: a.txBps > 0 ? "var(--color-violet)" : "var(--color-faint)" }}>
                          {fmtRate(a.txBps)}
                        </td>
                        <td className="num hidden px-2 py-1.5 text-right text-dim lg:table-cell">
                          ↓{fmtBytes(a.rxTotal)} ↑{fmtBytes(a.txTotal)}
                        </td>
                        <td className="num hidden truncate px-2 py-1.5 text-xs text-dim md:table-cell" title={a.remote ? `${a.remote}:${a.remotePort}` : undefined}>
                          {a.remote ? `${a.proto?.toUpperCase() ?? ""} ${a.remoteHost ?? a.remote}:${a.remotePort}` : DASH}
                        </td>
                        <td className="px-4 py-1.5 text-right">
                          {ruleable(a.name) && (
                            <Btn small variant={rule ? "default" : "ghost"} className={rule ? undefined : "opacity-60 group-hover:opacity-100"} onClick={() => setEditing({ app: a.name, path: a.path ?? "" })}>
                              {rule ? t("Düzenle") : t("Kural ekle")}
                            </Btn>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              {apps.length > FIRST_APPS && (
                <button className="cursor-pointer border-t border-line/60 py-2 text-xs text-dim hover:text-text" onClick={() => setShowAll(!showAll)}>
                  {showAll ? t("Daha az göster") : t("Tümünü göster ({n})", { n: apps.length })}
                </button>
              )}
            </>
          )}
        </Card>

        <div className="grid grid-cols-12 gap-4">
          <NetworkCard title={t("Hız ve ping")} className={cx("col-span-12", wifi && "xl:col-span-7")} />
          <div className={cx("col-span-12 flex flex-col gap-4", wifi && "xl:col-span-5")}>
            {wifi && <WifiCard w={wifi} />}
            <GameServerCard snap={snap.data} view={view.data} />
          </div>
        </div>

        {view.data?.running && view.data.available && <NewAppsCard onRule={(app, path) => setEditing({ app, path })} />}

        {view.data?.running && view.data.available && <ConnectionsCard apps={view.data.apps} />}

        <Card
          title={t("Ağ kuralları")}
          icon={<Ban />}
          bodyClass="flex flex-col gap-3"
          right={status?.busy ? <Badge tone="warn">{t("Uygulanıyor…")}</Badge> : rules.length > 0 && view.data?.running && view.data.elevated ? <Badge tone="ok">{t("Etkin")}</Badge> : null}
        >
          {rules.length === 0 ? (
            <Empty>{t("Henüz kural yok. Uygulamalar listesinde bir satırın üzerine gelip “Kural ekle”ye tıklayın.")}</Empty>
          ) : (
            <div className="flex flex-col divide-y divide-line/60">
              {rules.map((r) => (
                <div key={r.app} className="flex flex-wrap items-center gap-2 py-2 text-[13px]">
                  <span className="font-medium">{r.app}</span>
                  <RuleBadges rule={r} />
                  <Btn small className="ml-auto" onClick={() => setEditing({ app: r.app, path: r.path })}>
                    {t("Düzenle")}
                  </Btn>
                </div>
              ))}
            </div>
          )}
          {status?.error && <Notice tone="hot">{tb(status.error)}</Notice>}
          {rules.length > 0 && (!view.data?.running || !view.data.elevated) && (
            <Notice>{t("Kurallar, sensör köprüsü yönetici olarak çalışırken uygulanır. Köprü kapanınca kurallar Windows'tan kaldırılır.")}</Notice>
          )}
          <p className="text-[11px] leading-snug text-faint">
            {t("Kurallar geçicidir ve Windows'un kendi araçlarıyla uygulanır; uygulama ya da köprü kapanınca kaldırılır. Köprü beklenmedik şekilde kapanırsa internet kesme o anda kalkar; yükleme sınırı ise köprü yeniden açılınca ya da bilgisayar yeniden başlayınca kalkar. Listedeki yükleme hızı uygulamanın göndermeye çalıştığı miktardır; sınır ağ kartında uygulanır.")}
          </p>
        </Card>
      </div>
      {editing && <RuleModal app={editing.app} path={editing.path} rule={ruleFor(editing.app)} onClose={() => setEditing(null)} />}
    </div>
  );
}
