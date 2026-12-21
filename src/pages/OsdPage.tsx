import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowUp, Eye, LayoutGrid, ListChecks, MonitorPlay, Palette } from "lucide-react";
import { patchSettingsLocal, useHardware, useLatest, useSettings, useTelemetry } from "../lib/store";
import type { OverlayConfig, OverlayItem, OverlayItemId, OverlayPosition } from "../lib/types";
import { Badge, Btn, Card, Empty, Field, Input, Notice, PageHeader, Segmented, Select, Toggle, cx } from "../components/ui";
import { OSD_ITEMS, OSD_ITEM_MAP, Osd } from "../components/Osd";
import { t } from "../lib/i18n";

const POSITIONS: { id: OverlayPosition; label: string }[] = [
  { id: "topLeft", label: t("Sol üst") },
  { id: "topCenter", label: t("Üst orta") },
  { id: "topRight", label: t("Sağ üst") },
  { id: "bottomLeft", label: t("Sol alt") },
  { id: "bottomCenter", label: t("Alt orta") },
  { id: "bottomRight", label: t("Sağ alt") },
];

const SWATCHES = ["#22d3c5", "#ffffff", "#7dd957", "#ffd54a", "#ff9f43", "#ff5c8a", "#5ab0ff", "#c58bff"];

const PRESETS: { label: string; ids: OverlayItemId[] | "all" }[] = [
  { label: "Minimal", ids: ["fps"] },
  { label: t("Standart"), ids: ["fps", "low1", "frametime", "gpuUsage", "gpuTemp", "cpuUsage", "cpuTemp", "ram", "vram"] },
  { label: t("Tam"), ids: "all" },
];

/** Sample values shown in the preview when nothing is measuring that item. */
const PREVIEW_FALLBACK: Partial<Record<OverlayItemId, string>> = { fps: "144", low1: "112", frametime: "6.9", game: t("Oyun adı") };

function comboFromEvent(e: React.KeyboardEvent): string | null {
  const k = e.key;
  if (["Control", "Shift", "Alt", "Meta"].includes(k)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  let key = k.length === 1 ? k.toUpperCase() : k;
  if (key === " ") key = "Space";
  if (!parts.length && !/^F\d{1,2}$/.test(key)) return null;
  parts.push(key);
  return parts.join("+");
}

/** Saved items first (in their order), then any known id the saved config does not have yet. */
function mergedItems(items: OverlayItem[] | undefined): OverlayItem[] {
  const known = (items ?? []).filter((i) => OSD_ITEM_MAP[i.id]);
  const seen = new Set(known.map((i) => i.id));
  return [...known, ...OSD_ITEMS.filter((d) => !seen.has(d.id)).map((d) => ({ id: d.id as string, enabled: false, graph: false }))];
}

export default function OsdPage() {
  const [settings, update] = useSettings();
  const hw = useHardware();
  const history = useTelemetry();
  const sample = useLatest();
  const [offX, setOffX] = useState("12");
  const [offY, setOffY] = useState("12");
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const cfg = settings?.overlay;
  useEffect(() => {
    if (cfg) {
      setOffX(String(cfg.offsetX));
      setOffY(String(cfg.offsetY));
    }
  }, [cfg?.offsetX, cfg?.offsetY]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => void (timer.current && clearTimeout(timer.current)), []);

  if (!settings || !cfg)
    return (
      <div className="flex h-full flex-col">
        <PageHeader title={t("Oyun İçi Gösterge")} />
        <Empty>{t("Ayarlar yüklenemedi (arka uç çalışmıyor olabilir).")}</Empty>
      </div>
    );

  const items = mergedItems(cfg.items);
  const full: OverlayConfig = { ...cfg, items };

  /** Saves at once; `lazy` updates the screen now and saves after the drag settles. */
  const set = (patch: Partial<OverlayConfig>, lazy = false) => {
    const next = { ...full, ...patch };
    if (timer.current) clearTimeout(timer.current);
    if (lazy) {
      patchSettingsLocal({ overlay: next });
      timer.current = setTimeout(() => update({ overlay: next }), 150);
    } else update({ overlay: next });
  };

  const setItem = (id: string, patch: Partial<OverlayItem>) => set({ items: items.map((i) => (i.id === id ? { ...i, ...patch } : i)) });
  const move = (idx: number, dir: -1 | 1) => {
    const j = idx + dir;
    if (j < 0 || j >= items.length) return;
    const next = items.slice();
    [next[idx], next[j]] = [next[j], next[idx]];
    set({ items: next });
  };
  const applyPreset = (ids: OverlayItemId[] | "all") => {
    if (ids === "all") return set({ items: items.map((i) => ({ ...i, enabled: true })) });
    // chosen ids first in the preset's order, the rest keep their relative order
    const chosen = ids.map((id) => items.find((i) => i.id === id)).filter((i): i is OverlayItem => !!i).map((i) => ({ ...i, enabled: true }));
    const rest = items.filter((i) => !ids.includes(i.id as OverlayItemId)).map((i) => ({ ...i, enabled: false }));
    set({ items: [...chosen, ...rest] });
  };
  const commitOffset = (key: "offsetX" | "offsetY", raw: string, setter: (v: string) => void) => {
    const v = Math.min(2000, Math.max(0, Math.round(Number(raw) || 0)));
    setter(String(v));
    if (v !== cfg[key]) set({ [key]: v });
  };

  const monitors = hw?.monitors ?? [];
  const enabledCount = items.filter((i) => i.enabled).length;
  const align = {
    topLeft: "items-start justify-start",
    topCenter: "items-start justify-center",
    topRight: "items-start justify-end",
    bottomLeft: "items-end justify-start",
    bottomCenter: "items-end justify-center",
    bottomRight: "items-end justify-end",
  }[cfg.position] ?? "items-start justify-start";

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Oyun İçi Gösterge")}
        sub={t("Oyunların üzerinde duran, tıklamaları geçiren canlı gösterge (OSD)")}
        right={
          <>
            <Badge tone={cfg.enabled ? "ok" : "dim"}>{cfg.enabled ? t("Açık") : t("Kapalı")}</Badge>
            <Btn variant={cfg.enabled ? "default" : "primary"} onClick={() => set({ enabled: !cfg.enabled })}>
              <MonitorPlay /> {cfg.enabled ? t("Göstergeyi kapat") : t("Göstergeyi aç")}
            </Btn>
          </>
        }
      />
      <div className="grid min-h-0 flex-1 grid-cols-12 gap-4">
        <div className="col-span-12 flex min-h-0 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0 lg:col-span-7">
          <Card title={t("Önizleme")} icon={<Eye />} right={<span className="text-[11px] text-faint">{t("canlı veri")}</span>}>
            <div
              className={cx("flex h-64 overflow-hidden rounded-lg border border-line2 p-4", align)}
              style={{ background: "radial-gradient(120% 90% at 70% 20%, #3b5a7a 0%, #1d2b3c 35%, #0b1119 70%), linear-gradient(160deg, #24364a, #0a0f15)" }}
            >
              {enabledCount ? <Osd config={full} sample={sample} history={history} fallback={PREVIEW_FALLBACK} /> : <span className="text-[13px] text-dim">{t("Hiç öğe seçili değil.")}</span>}
            </div>
            <div className="mt-2 text-xs leading-snug text-dim">{t("Önizleme gerçek boyuttadır. “örnek” işaretli değerler, o an ölçüm olmadığı için yer tutucu olarak gösterilir.")}</div>
          </Card>

          <Card
            title={t("Öğeler ({a}/{b})", { a: enabledCount, b: items.length })}
            icon={<ListChecks />}
            right={PRESETS.map((p) => (
              <Btn key={p.label} small onClick={() => applyPreset(p.ids)}>
                {p.label}
              </Btn>
            ))}
            bodyClass="p-0"
          >
            {items.map((it, idx) => {
              const def = OSD_ITEM_MAP[it.id];
              return (
                <div key={it.id} className={cx("flex items-center gap-2 border-b border-line px-4 py-2 last:border-b-0", !it.enabled && "opacity-60")}>
                  <Toggle checked={it.enabled} onChange={(v) => setItem(it.id, { enabled: v })} />
                  <span className="num w-10 shrink-0 text-[11px] text-faint">{def.group}</span>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px]">{def.name}</div>
                    <div className="truncate text-xs text-dim">{def.desc}</div>
                  </div>
                  {def.series ? (
                    <label className="flex shrink-0 cursor-pointer items-center gap-1 text-xs text-dim">
                      <input type="checkbox" checked={it.graph} onChange={(e) => setItem(it.id, { graph: e.target.checked })} className="accent-[var(--color-accent)]" />
                      {t("Grafik")}
                    </label>
                  ) : (
                    <span className="w-[52px] shrink-0" />
                  )}
                  <Btn small variant="ghost" disabled={idx === 0} onClick={() => move(idx, -1)} title={t("Yukarı taşı")}>
                    <ArrowUp />
                  </Btn>
                  <Btn small variant="ghost" disabled={idx === items.length - 1} onClick={() => move(idx, 1)} title={t("Aşağı taşı")}>
                    <ArrowDown />
                  </Btn>
                </div>
              );
            })}
          </Card>
        </div>

        <div className="col-span-12 flex min-h-0 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0 lg:col-span-5">
          <Card title={t("Genel")} icon={<MonitorPlay />}>
            <Toggle checked={cfg.enabled} onChange={(v) => set({ enabled: v })} label={t("Göstergeyi göster")} hint={t("Kısayol tuşuyla oyun içinden de açıp kapatabilirsiniz.")} />
            <Toggle checked={cfg.onlyInGame} onChange={(v) => set({ onlyInGame: v })} label={t("Yalnızca oyun sırasında göster")} hint={t("Bir oyun algılandığında ya da kare ölçümü geldiğinde görünür, diğer zamanlarda gizlenir.")} />
            <Field label={t("Kısayol tuşu")} hint={t("Kutuya tıklayıp tuş kombinasyonuna basın (ör. Ctrl+Alt+O)")}>
              <div className="flex gap-1.5">
                <Input
                  className="num w-36 text-center"
                  value={cfg.hotkey}
                  readOnly
                  placeholder={t("Tuşa basın…")}
                  onKeyDown={(e) => {
                    e.preventDefault();
                    const c = comboFromEvent(e);
                    if (c) set({ hotkey: c });
                  }}
                />
                <Btn onClick={() => set({ hotkey: "" })}>{t("Kaldır")}</Btn>
              </div>
            </Field>
          </Card>

          <Card title={t("Konum")} icon={<LayoutGrid />}>
            <div className="flex flex-wrap items-start gap-4">
              <div className="grid w-44 shrink-0 grid-cols-3 gap-1 rounded-lg border border-line2 bg-black/40 p-1.5">
                {POSITIONS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    title={p.label}
                    onClick={() => set({ position: p.id })}
                    className={cx(
                      "h-9 cursor-pointer rounded-md border text-[11px] transition-colors",
                      cfg.position === p.id ? "border-accent bg-accent/20 text-accent" : "border-line2 bg-panel2 text-dim hover:text-text",
                    )}
                  >
                    {p.label}
                  </button>
                ))}
              </div>
              <div className="min-w-0 flex-1">
                <Field label={t("Yatay boşluk (px)")}>
                  <Input type="number" min={0} max={2000} className="num w-20 text-right" value={offX} onChange={(e) => setOffX(e.target.value)} onBlur={() => commitOffset("offsetX", offX, setOffX)} onKeyDown={(e) => e.key === "Enter" && commitOffset("offsetX", offX, setOffX)} />
                </Field>
                <Field label={t("Dikey boşluk (px)")}>
                  <Input type="number" min={0} max={2000} className="num w-20 text-right" value={offY} onChange={(e) => setOffY(e.target.value)} onBlur={() => commitOffset("offsetY", offY, setOffY)} onKeyDown={(e) => e.key === "Enter" && commitOffset("offsetY", offY, setOffY)} />
                </Field>
              </div>
            </div>
            <Field label={t("Monitör")} hint={monitors.length > 1 ? t("Göstergenin duracağı ekran") : t("Tek monitör algılandı")}>
              <Select
                value={String(Math.min(cfg.monitor, Math.max(0, monitors.length - 1)))}
                onChange={(v) => set({ monitor: Number(v) })}
                disabled={monitors.length < 2}
                className="max-w-56"
                options={monitors.length ? monitors.map((m, i) => ({ value: String(i), label: `${i + 1}: ${m.name} ${m.width}×${m.height} @${m.refreshHz}Hz${m.primary ? t(" (birincil)") : ""}` })) : [{ value: "0", label: t("Birincil monitör") }]}
              />
            </Field>
          </Card>

          <Card title={t("Görünüm")} icon={<Palette />}>
            <Field label={t("Yerleşim")}>
              <Segmented value={cfg.layout === "horizontal" ? "horizontal" : "vertical"} onChange={(v) => set({ layout: v })} options={[{ value: "vertical", label: t("Dikey") }, { value: "horizontal", label: t("Yatay") }]} />
            </Field>
            <Field label={t("Boyut")} hint={`×${cfg.scale.toFixed(2)}`}>
              <input type="range" min={0.6} max={2.5} step={0.05} value={cfg.scale} onChange={(e) => set({ scale: Number(e.target.value) }, true)} className="w-44" />
            </Field>
            <Field label={t("Arka plan opaklığı")} hint={`${t("%{n}", { n: Math.round(cfg.bgOpacity * 100) })}${cfg.bgOpacity === 0 ? t(" — plaka yok") : ""}`}>
              <input type="range" min={0} max={1} step={0.05} value={cfg.bgOpacity} onChange={(e) => set({ bgOpacity: Number(e.target.value) }, true)} className="w-44" />
            </Field>
            <Field label={t("Değer rengi")}>
              <div className="flex items-center gap-1.5">
                {SWATCHES.map((c) => (
                  <button
                    key={c}
                    type="button"
                    title={c}
                    onClick={() => set({ color: c })}
                    className={cx("size-5 cursor-pointer rounded-md border", cfg.color.toLowerCase() === c ? "border-white" : "border-line2")}
                    style={{ background: c }}
                  />
                ))}
                <input type="color" value={/^#[0-9a-f]{6}$/i.test(cfg.color) ? cfg.color : "#22d3c5"} onChange={(e) => set({ color: e.target.value }, true)} className="h-7 w-8 cursor-pointer rounded-lg border border-line2 bg-transparent p-0" />
              </div>
            </Field>
            <Toggle checked={cfg.showLabels} onChange={(v) => set({ showLabels: v })} label={t("Etiketleri göster")} hint={t("GPU / CPU / RAM grup etiketleri ve öğe adları.")} />
            <Toggle checked={cfg.colorByValue} onChange={(v) => set({ colorByValue: v })} label={t("Değere göre renklendir")} hint={t("Sıcaklık ≥75°C sarı, ≥88°C kırmızı; kullanım ≥%90 sarı; FPS <50 sarı, <30 kırmızı.")} />
          </Card>

          <Notice tone="accent">
            {t("Gösterge, oyunun üzerine çizilen şeffaf bir penceredir; oyuna kod enjekte etmez, bu yüzden anti-cheat ile sorun çıkarmaz.")} <b>{t("Çerçevesiz / pencereli tam ekran")}</b> {t("modundaki oyunların üzerinde görünür;")} <b>{t("özel (exclusive) tam ekran")}</b> {t("modunda görünmez. FPS, %1 low ve kare süresi için")} <b>{t("yönetici olarak çalışan sensör köprüsü")}</b> {t("gerekir (Sensörler & Fanlar → Gelişmiş sensörleri başlat).")}
          </Notice>
        </div>
      </div>
    </div>
  );
}
