import { useEffect, useRef, useState } from "react";
import { Network } from "lucide-react";
import { api } from "../lib/api";
import { usePoll, useSettings } from "../lib/store";
import { DASH, tail } from "../lib/format";
import { liveTime } from "../lib/chartTime";
import { t, tb } from "../lib/i18n";
import type { NetSnapshot } from "../lib/types";
import { Legend, LineChart, Sparkline } from "./charts";
import { Badge, Card, Empty, Input } from "./ui";

const HISTORY = 60;
const KIND: Record<string, string> = { wifi: t("Kablosuz"), ethernet: t("Kablolu"), other: t("Bağlı") };

/** Bytes per second as bits per second, the way connection speeds are quoted. */
export function fmtRate(bps: number | null | undefined): string {
  if (bps == null) return DASH;
  const bits = bps * 8;
  if (bits >= 1e9) return (bits / 1e9).toFixed(2) + " Gbit/s";
  if (bits >= 1e6) return (bits / 1e6).toFixed(1) + " Mbit/s";
  if (bits >= 1e3) return (bits / 1e3).toFixed(0) + " kbit/s";
  return bits.toFixed(0) + " bit/s";
}

/** Bytes per second as Mbit/s, for the charts. */
export const mbit = (bps: number | null) => (bps == null ? null : (bps * 8) / 1e6);

const fmtTotal = (b: number) => (b >= 1e9 ? (b / 1e9).toFixed(2) + " GB" : (b / 1e6).toFixed(0) + " MB");

function pingColor(ms: number | null | undefined): string {
  if (ms == null) return "var(--color-faint)";
  if (ms >= 150) return "var(--color-hot)";
  if (ms >= 60) return "var(--color-warn)";
  return "var(--color-ok)";
}

/** Live download / upload of the connected adapters and the round-trip time to a host. */
export function NetworkCard({ title = t("Ağ"), className }: { title?: string; className?: string }) {
  const [settings, update] = useSettings();
  const net = usePoll<NetSnapshot>(() => api.getNetwork(), 2000);
  const [hist, setHist] = useState<{ rx: (number | null)[]; tx: (number | null)[]; ping: (number | null)[] }>({ rx: [], tx: [], ping: [] });
  const [host, setHost] = useState<string | null>(null);
  const lastSeen = useRef<NetSnapshot | null>(null);

  useEffect(() => {
    const d = net.data;
    if (!d || d === lastSeen.current) return;
    lastSeen.current = d;
    const up = d.adapters.filter((a) => a.connected);
    const sum = (k: "rxBps" | "txBps") => (up.some((a) => a[k] != null) ? up.reduce((s, a) => s + (a[k] ?? 0), 0) : null);
    setHist((h) => ({
      rx: [...h.rx, sum("rxBps")].slice(-HISTORY),
      tx: [...h.tx, sum("txBps")].slice(-HISTORY),
      ping: [...h.ping, d.pingHost ? d.pingMs : null].slice(-HISTORY),
    }));
  }, [net.data]);

  const d = net.data;
  const rx = hist.rx[hist.rx.length - 1];
  const tx = hist.tx[hist.tx.length - 1];
  const lost = hist.ping.length ? hist.ping.filter((p) => p == null).length : 0;
  const answered = hist.ping.filter((p): p is number => p != null);
  const avg = answered.length ? Math.round(answered.reduce((a, b) => a + b, 0) / answered.length) : null;
  const jitter = answered.length > 1 ? Math.round(answered.slice(1).reduce((s, p, i) => s + Math.abs(p - answered[i]), 0) / (answered.length - 1)) : null;

  const connected = d?.adapters.filter((a) => a.connected) ?? [];
  const idle = d?.adapters.filter((a) => !a.connected) ?? [];

  const saveHost = () => {
    if (host == null || !settings) return;
    if (host.trim() !== settings.pingHost) update({ pingHost: host.trim() });
    setHost(null);
  };

  return (
    <Card title={title} icon={<Network />} className={className} bodyClass="flex flex-col gap-3 p-4">
      {!d ? (
        <Empty>{net.error ?? t("Okunuyor…")}</Empty>
      ) : (
        <>
          <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
            <div>
              <div className="text-[11px] text-faint">{t("İndirme")}</div>
              <div className="num text-lg font-semibold text-accent">{fmtRate(rx)}</div>
            </div>
            <div>
              <div className="text-[11px] text-faint">{t("Yükleme")}</div>
              <div className="num text-lg font-semibold" style={{ color: "var(--color-violet)" }}>
                {fmtRate(tx)}
              </div>
            </div>
            <div>
              <div className="text-[11px] text-faint">{t("Ping")} {d.pingHost ? `(${d.pingHost})` : ""}</div>
              <div className="num text-lg font-semibold" style={{ color: pingColor(d.pingMs) }}>
                {!d.pingHost ? t("Kapalı") : d.pingMs != null ? `${d.pingMs} ms` : d.pingError ? t("Hata") : t("Yanıt yok")}
              </div>
            </div>
            <div className="num text-[11px] leading-relaxed text-dim">
              <div>{t("Ortalama:")} {avg != null ? `${avg} ms` : DASH}</div>
              <div>{t("Dalgalanma:")} {jitter != null ? `${jitter} ms` : DASH}</div>
              <div className={lost ? "text-warn" : undefined}>
                {t("Kayıp:")} {hist.ping.length ? `${lost}/${hist.ping.length}` : DASH}
              </div>
            </div>
          </div>
          <LineChart
            className="h-36"
            unit=" Mbit/s"
            digits={1}
            time={liveTime(HISTORY * 2, 2)}
            series={[
              { label: t("İndirme"), data: tail(hist.rx, HISTORY).map(mbit), color: "var(--color-accent)", fill: true },
              { label: t("Yükleme"), data: tail(hist.tx, HISTORY).map(mbit), color: "var(--color-violet)" },
            ]}
          />
          <div className="flex items-center justify-between gap-3">
            <Legend
              items={[
                { color: "var(--color-accent)", label: t("İndirme") },
                { color: "var(--color-violet)", label: t("Yükleme") },
              ]}
            />
            <div className="h-6 w-28">
              <Sparkline data={hist.ping} color={pingColor(avg)} className="h-full" />
            </div>
          </div>
          {d.pingError && <div className="text-xs text-warn">{tb(d.pingError)}</div>}
          <div className="flex flex-col gap-1.5 border-t border-line/60 pt-3">
            {connected.map((a) => (
              <div key={a.index} className="flex flex-wrap items-center gap-2 text-xs">
                <span className="font-medium">{a.name}</span>
                <Badge tone="ok">{KIND[a.kind] ?? a.kind}</Badge>
                <span className="truncate text-faint">{a.description}</span>
                <span className="num ml-auto text-dim">
                  {a.linkMbps != null && `${t("Bağlantı")} ${a.linkMbps >= 1000 ? (a.linkMbps / 1000).toFixed(1) + " Gbit/s" : a.linkMbps.toFixed(0) + " Mbit/s"} · `}
                  {t("Toplam")} ↓{fmtTotal(a.rxTotal)} ↑{fmtTotal(a.txTotal)}
                </span>
              </div>
            ))}
            {/* One Wi-Fi card can show up as five adapters: all that are not connected share a line. */}
            {idle.length > 0 && (
              <div className="flex items-center gap-2 text-xs text-faint" title={idle.map((a) => `${a.name}: ${a.description}`).join("\n")}>
                <Badge>{t("Bağlı değil")}</Badge>
                <span className="min-w-0 truncate">{idle.map((a) => a.name).join(", ")}</span>
              </div>
            )}
            {!d.adapters.length && <Empty>{t("Ağ bağdaştırıcısı bulunamadı")}</Empty>}
          </div>
          {settings && (
            <label className="flex items-center gap-2 text-xs text-dim">
              <span className="shrink-0">{t("Ping adresi")}</span>
              <Input
                className="h-7 w-40 text-xs"
                value={host ?? settings.pingHost}
                placeholder={t("boş = kapalı")}
                onChange={(e) => setHost(e.target.value)}
                onBlur={saveHost}
                onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
                spellCheck={false}
              />
              <span className="text-faint">{t("Oyun sunucusunun adresini yazarak gecikmeyi izleyebilirsiniz.")}</span>
            </label>
          )}
        </>
      )}
    </Card>
  );
}
