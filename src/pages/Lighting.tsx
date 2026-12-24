import { useEffect, useRef, useState } from "react";
import { Keyboard, Lightbulb, Play, Plus, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { call, patchSettingsLocal, useLatest, usePoll, useSettings } from "../lib/store";
import { DEFAULT_TEMP_STOPS, LIGHT_SPEED_MAX, LIGHT_SPEED_NORMAL, TEMP_STOPS_MAX, TEMP_STOPS_MIN, hasLightSpeed, tempStopsError } from "../lib/types";
import type { BridgeState, RgbConfig, RgbMode, TempStop } from "../lib/types";
import { Badge, Btn, Card, Empty, Input, Notice, PageHeader, Segmented, cx } from "../components/ui";
import { LightScheduleCard } from "../components/LightScheduleCard";
import { BrightnessCard } from "../components/BrightnessCard";
import { ColorModeCard } from "../components/ColorModeCard";
import { t, tb } from "../lib/i18n";

const SWATCHES = ["#ff0000", "#ff6a00", "#ffd000", "#35ff00", "#00ffc8", "#00b4ff", "#0040ff", "#8a2be2", "#ff00c8", "#ffffff"];

const MODES: { value: RgbMode; label: string; desc: string }[] = [
  { value: "static", label: t("Sabit renk"), desc: t("Işıklar seçtiğiniz tek renkte yanar.") },
  { value: "rainbow", label: t("Gökkuşağı"), desc: t("Denetleyicinin kendi renk döngüsü efekti.") },
  {
    value: "temperature",
label: t("Sıcaklığa göre"),
desc: t("Renk, CPU ve GPU'dan sıcak olanı izler. Hangi sıcaklıkta hangi rengin yanacağını aşağıdan seçin; aradaki sıcaklıklarda renkler karışır. Renk değişirken ışık yeni renge yumuşakça geçer."),
  },
  {
    value: "breathing",
label: t("Nefes"),
desc: t("Seçtiğiniz renk yumuşakça kısılıp yeniden parlar. Renk sürekli güncellendiği için dizüstü klavyelerde gömülü denetleyiciye biraz daha sık yazılır."),
  },
  { value: "off", label: t("Kapalı"), desc: t("Aydınlatma kapatılır.") },
];

const clamp255 = (n: number) => Math.min(255, Math.max(0, Math.round(n) || 0));
const toHex = (r: number, g: number, b: number) => "#" + [r, g, b].map((v) => clamp255(v).toString(16).padStart(2, "0")).join("");
function fromHex(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Colour at temperature t along the stops, blended linearly like temperature_color() in the backend (preview only). */
function tempPreview(t: number | null, stops: TempStop[]): string {
  if (t == null || tempStopsError(stops)) return toHex(stops[0].r, stops[0].g, stops[0].b);
  const last = stops[stops.length - 1];
  if (t <= stops[0].tempC) return toHex(stops[0].r, stops[0].g, stops[0].b);
  if (t >= last.tempC) return toHex(last.r, last.g, last.b);
  const i = stops.findIndex((s) => t <= s.tempC);
  const [a, b] = [stops[i - 1], stops[i]];
  const k = (t - a.tempC) / (b.tempC - a.tempC);
  return toHex(a.r + (b.r - a.r) * k, a.g + (b.g - a.g) * k, a.b + (b.b - a.b) * k);
}

/** CSS gradient with each stop placed at its temperature. */
function stopsGradient(stops: TempStop[]): string {
  const lo = stops[0].tempC;
  const span = Math.max(1, stops[stops.length - 1].tempC - lo);
  const parts = stops.map((s) => `${toHex(s.r, s.g, s.b)} ${Math.min(100, Math.max(0, ((s.tempC - lo) / span) * 100)).toFixed(1)}%`);
  return `linear-gradient(90deg, ${parts.join(", ")})`;
}

const LABELS = [t("En serin"), t("Serin"), t("Ilık"), t("Sıcak"), t("Çok sıcak"), t("En sıcak")];

function TempStopsEditor({ stops, hotter, onChange }: { stops: TempStop[]; hotter: number; onChange: (next: TempStop[], now: boolean) => void }) {
  const error = tempStopsError(stops);
  const set = (i: number, patch: Partial<TempStop>, now: boolean) => onChange(stops.map((s, j) => (j === i ? { ...s, ...patch } : s)), now);
  const add = () => {
    // New stop halfway between the two hottest ones, in their blended colour.
    const [a, b] = [stops[stops.length - 2], stops[stops.length - 1]];
    const mid = Math.round((a.tempC + b.tempC) / 2);
    const c = fromHex(tempPreview(mid, stops)) ?? [a.r, a.g, a.b];
    const next = [...stops.slice(0, -1), { tempC: mid, r: c[0], g: c[1], b: c[2] }, b];
    onChange(next, true);
  };
  const remove = (i: number) => onChange(stops.filter((_, j) => j !== i), true);
  const label = (i: number) => (i === 0 ? LABELS[0] : i === stops.length - 1 ? LABELS[5] : LABELS[Math.min(4, i)]);

  return (
    <div>
      <div className="mb-1.5 text-[13px] font-semibold">{t("Sıcaklık renkleri")}</div>
      <div className="mb-3 flex items-center gap-3 text-xs text-dim">
        <div className="h-2.5 w-64 rounded-full border border-line2" style={{ background: stopsGradient(stops) }} />
        <span className="num">
          {stops[0].tempC}°C → {stops[stops.length - 1].tempC}°C
        </span>
        <span className="num" style={{ color: tempPreview(hotter < 0 ? null : hotter, stops) }}>
          {hotter < 0 ? t("sıcaklık verisi yok") : t("şu an {temp}°C", { temp: hotter.toFixed(0) })}
        </span>
      </div>
      <div className="flex flex-col gap-2">
        {stops.map((s, i) => (
          <div key={i} className="flex flex-wrap items-center gap-2">
            <span className="w-20 text-xs text-dim">{label(i)}</span>
            <input
              type="color"
              value={toHex(s.r, s.g, s.b)}
              onChange={(e) => {
                const c = fromHex(e.target.value);
                if (c) set(i, { r: c[0], g: c[1], b: c[2] }, false);
              }}
              className="h-8 w-12 cursor-pointer rounded-lg border border-line2 bg-panel2 p-0.5"
              aria-label={t("{label} rengi", { label: label(i) })}
            />
            <div className="flex flex-wrap gap-1">
              {SWATCHES.map((h) => (
                <button
                  key={h}
                  type="button"
                  title={h}
                  onClick={() => {
                    const c = fromHex(h)!;
                    set(i, { r: c[0], g: c[1], b: c[2] }, true);
                  }}
                  className={cx("size-5 cursor-pointer rounded-md border", toHex(s.r, s.g, s.b) === h ? "border-white" : "border-line2")}
                  style={{ background: h }}
                />
              ))}
            </div>
            <span className="ml-2 text-xs text-dim">{i === 0 ? t("ve altı") : i === stops.length - 1 ? t("ve üstü") : ""}</span>
            <Input
              type="number"
              min={0}
              max={120}
              step={1}
              className="num w-16 text-center"
              value={Number.isFinite(s.tempC) ? s.tempC : ""}
              aria-label={t("{label} sıcaklığı", { label: label(i) })}
              onChange={(e) => set(i, { tempC: e.target.value === "" ? NaN : Number(e.target.value) }, false)}
            />
            <span className="text-xs text-dim">°C</span>
            {stops.length > TEMP_STOPS_MIN && (
              <Btn small onClick={() => remove(i)} aria-label={t("{label} durağını sil", { label: label(i) })} title={t("Durağı sil")}>
                <Trash2 />
              </Btn>
            )}
          </div>
        ))}
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-3">
        {stops.length < TEMP_STOPS_MAX && (
          <Btn small onClick={add}>
            <Plus /> {t("Durak ekle")}
          </Btn>
        )}
        <Btn small onClick={() => onChange(DEFAULT_TEMP_STOPS, true)}>
          {t("Varsayılana dön")}
        </Btn>
        {error ? <span className="text-xs text-hot">{t("{error}; düzeltilene kadar uygulanmaz.", { error: tb(error) })}</span> : null}
      </div>
    </div>
  );
}

function KeyboardPreview({ color, level, rainbow }: { color: string; level: number; rainbow: boolean }) {
  const rows = [14, 14, 13, 12, 9];
  const alpha = 0.15 + 0.85 * level;
  return (
    <div className="rounded-lg border border-line2 bg-black/60 p-4" style={{ boxShadow: level > 0 ? `0 0 ${24 + 40 * level}px -12px ${color}` : undefined }}>
      <div className="flex flex-col gap-1.5">
        {rows.map((n, r) => (
          <div key={r} className="flex gap-1.5">
            {Array.from({ length: n }).map((_, i) => {
              const c = rainbow ? `hsl(${((i / n) * 300 + r * 12).toFixed(0)} 100% 55%)` : color;
              const wide = r === 4 && i === 4;
              return (
                <div
                  key={i}
                  className={cx("h-7 rounded-[3px] border border-white/5 bg-panel2 transition-all duration-300", wide ? "flex-[5]" : "flex-1")}
                  style={
                    level > 0
                      ? { boxShadow: `inset 0 -2px 6px -1px ${c}, 0 0 8px -2px ${c}`, borderColor: c, opacity: alpha }
                      : { opacity: 0.35 }
                  }
                />
              );
            })}
          </div>
        ))}
      </div>
    </div>
  );
}

/** Board / case lighting: a row of LEDs, like an ARGB strip. */
function StripPreview({ color, level, rainbow }: { color: string; level: number; rainbow: boolean }) {
  const n = 24;
  return (
    <div className="rounded-lg border border-line2 bg-black/60 p-6" style={{ boxShadow: level > 0 ? `0 0 ${24 + 40 * level}px -12px ${color}` : undefined }}>
      <div className="flex gap-2">
        {Array.from({ length: n }).map((_, i) => {
          const c = rainbow ? `hsl(${((i / n) * 360).toFixed(0)} 100% 55%)` : color;
          return (
            <div
              key={i}
              className="h-4 flex-1 rounded-full bg-panel2 transition-all duration-300"
              style={level > 0 ? { background: c, boxShadow: `0 0 10px 1px ${c}`, opacity: 0.15 + 0.85 * level } : { opacity: 0.35 }}
            />
          );
        })}
      </div>
    </div>
  );
}

export default function Lighting() {
  const [settings] = useSettings();
  const latest = useLatest();
  const { data: bridge, refresh } = usePoll<BridgeState>(() => api.bridgeStatus(), 2000);
  const rgb = bridge?.rgb ?? null;
  const supported = !!rgb?.supported;
  const msi = rgb?.kind === "msi-mystic-light";
  const board = rgb?.kind === "rgb-fusion2" || msi;
  const boardName = msi ? "MSI Mystic Light" : "Gigabyte RGB Fusion 2";
  const maxB = Math.max(1, rgb?.maxBrightness ?? 4);

  const [cfg, setCfg] = useState<RgbConfig>({ mode: "static", r: 0, g: 180, b: 255, brightness: 2 });
  const [hex, setHex] = useState("#00b4ff");
  const [busy, setBusy] = useState(false);
  const inited = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Start from the saved config, else from what the keyboard currently shows.
  useEffect(() => {
    if (inited.current) return;
    if (settings?.rgb) {
      inited.current = true;
      setCfg(settings.rgb);
      setHex(toHex(settings.rgb.r, settings.rgb.g, settings.rgb.b));
    } else if (settings && rgb?.supported) {
      inited.current = true;
      const c: RgbConfig = { mode: rgb.rainbow ? "rainbow" : rgb.brightness === 0 ? "off" : "static", r: rgb.r, g: rgb.g, b: rgb.b, brightness: rgb.brightness || 2 };
      setCfg(c);
      setHex(toHex(c.r, c.g, c.b));
    }
  }, [settings, rgb]);

  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );

  const apply = async (c: RgbConfig, announce = false) => {
    if (!supported) return;
    setBusy(true);
    const ok = await call(api.rgbApply(c).then(() => true), announce ? t("Aydınlatma uygulandı") : undefined);
    setBusy(false);
    if (ok) patchSettingsLocal({ rgb: c });
    void refresh();
  };

  /** now = apply immediately (swatch, mode); otherwise debounce (slider / picker drag). */
  const change = (patch: Partial<RgbConfig>, now: boolean) => {
    const next = { ...cfg, ...patch };
    inited.current = true;
    setCfg(next);
    if (patch.r != null || patch.g != null || patch.b != null) setHex(toHex(next.r, next.g, next.b));
    if (timer.current) clearTimeout(timer.current);
    // Half-typed stops (e.g. "7" on the way to "75") stay local until they are valid again.
    if (next.tempStops && tempStopsError(next.tempStops)) return;
    if (now) void apply(next);
    else timer.current = setTimeout(() => void apply(next), 90);
  };

  const setColor = (h: string, now: boolean) => {
    const c = fromHex(h);
    if (c) change({ r: c[0], g: c[1], b: c[2], ...(cfg.mode === "static" || cfg.mode === "breathing" ? {} : { mode: "static" as RgbMode }) }, now);
  };

  const hotter = Math.max(latest?.cpu.tempC ?? -1, latest?.gpu?.tempC ?? -1);
  const stops = cfg.tempStops ?? DEFAULT_TEMP_STOPS;
  const stopsInvalid = cfg.mode === "temperature" && !!tempStopsError(stops);
  const previewColor = cfg.mode === "temperature" ? tempPreview(hotter < 0 ? null : hotter, stops) : toHex(cfg.r, cfg.g, cfg.b);
  const previewLevel = cfg.mode === "off" || settings?.lightsOff ? 0 : cfg.brightness / maxB;
  const speed = cfg.speed ?? LIGHT_SPEED_NORMAL;
  const modeInfo = MODES.find((m) => m.value === cfg.mode);
  const running = bridge?.status === "running";

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Aydınlatma")}
        sub={board ? t("Anakart / kasa RGB aydınlatması ({name})", { name: boardName }) : t("Klavye ve anakart RGB aydınlatması")}
        right={
          <>
            {supported && <Badge tone="ok">{board ? rgb?.product || boardName : rgb?.kind ?? "RGB"}</Badge>}
            {!running && (
              <Btn variant="primary" disabled={bridge?.status === "starting"} onClick={() => void call(api.bridgeStart(settings?.bridgeElevated ?? true)).then(refresh)}>
                <Play /> {bridge?.status === "starting" ? t("Başlatılıyor…") : t("Sensör köprüsünü başlat")}
              </Btn>
            )}
          </>
        }
      />

      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0">
        {!running ? (
          <Card>
            <Empty>
              {t("Aydınlatma yardımcı köprü üzerinden kontrol edilir. Köprüyü (yönetici olarak) başlatın; Windows UAC onayı sorulur.")}
              {bridge?.message ? <div className="mt-2 text-hot">{tb(bridge.message)}</div> : null}
            </Empty>
          </Card>
        ) : !supported ? (
          <Card>
            <Empty>
              {t("Desteklenen bir aydınlatma aygıtı algılanmadı. Şimdilik Gigabyte / AORUS anakartların RGB Fusion 2 denetleyicisi, MSI anakartların Mystic Light denetleyicisi, Uniwill / Tongfang kasalı dizüstülerin tek bölgeli RGB klavyeleri ve Clevo kasalı dizüstülerin bölgeli RGB klavyeleri destekleniyor.")}
              {!bridge?.elevated ? <div className="mt-2 text-warn">{t("Köprü yönetici olarak çalışmıyor; EC'ye erişim için yönetici izni gerekir.")}</div> : null}
            </Empty>
          </Card>
        ) : (
          <>
            {settings?.lightsOff && (
              <Notice tone="accent">
                <div className="flex flex-wrap items-center gap-3">
                  <span className="min-w-60 flex-1">{t("Işıklar tepsi menüsünden ya da kısayolla kapatıldı. Aşağıdan bir ışık seçince de açılır.")}</span>
                  <Btn small variant="primary" onClick={() => void call(api.toggleLights())}>
                    {t("Işıkları aç")}
                  </Btn>
                </div>
              </Notice>
            )}
            <Card title={t("Önizleme")} icon={board ? <Lightbulb /> : <Keyboard />}>
              {board ? (
                <StripPreview color={previewColor} level={previewLevel} rainbow={cfg.mode === "rainbow"} />
              ) : (
                <KeyboardPreview color={previewColor} level={previewLevel} rainbow={cfg.mode === "rainbow"} />
              )}
            </Card>

            <Card title={board ? t("Anakart / Kasa Aydınlatması") : t("Klavye Aydınlatması")} icon={<Lightbulb />} bodyClass="flex flex-col gap-4">
              <div>
                <div className="mb-1.5 flex flex-wrap items-center gap-4">
                  <span className="text-[13px] font-semibold">{t("Mod")}</span>
                  <Segmented<RgbMode> value={cfg.mode} onChange={(m) => change({ mode: m }, true)} options={MODES.map((m) => ({ value: m.value, label: m.label }))} />
                </div>
                <div className="text-xs text-dim">{modeInfo?.desc}</div>
              </div>

              {cfg.mode === "temperature" ? (
                <TempStopsEditor stops={stops} hotter={hotter} onChange={(next, now) => change({ tempStops: next }, now)} />
              ) : (
              <div className={cx(cfg.mode !== "static" && cfg.mode !== "breathing" && "opacity-50")}>
                <div className="mb-1.5 text-[13px] font-semibold">{t("Renk")}</div>
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    type="color"
                    value={toHex(cfg.r, cfg.g, cfg.b)}
                    onChange={(e) => setColor(e.target.value, false)}
                    className="h-8 w-12 cursor-pointer rounded-lg border border-line2 bg-panel2 p-0.5"
                    aria-label={t("Renk seç")}
                  />
                  <Input
                    className="num w-24 text-center"
                    value={hex}
                    maxLength={7}
                    onChange={(e) => {
                      setHex(e.target.value);
                      if (fromHex(e.target.value)) setColor(e.target.value, false);
                    }}
                    onBlur={() => setHex(toHex(cfg.r, cfg.g, cfg.b))}
                  />
                  <div className="flex flex-wrap gap-1.5">
                    {SWATCHES.map((s) => (
                      <button
                        key={s}
                        type="button"
                        title={s}
                        onClick={() => setColor(s, true)}
                        className={cx(
                          "size-6 cursor-pointer rounded-lg border transition-transform hover:scale-110",
                          toHex(cfg.r, cfg.g, cfg.b) === s && (cfg.mode === "static" || cfg.mode === "breathing") ? "border-white" : "border-line2",
                        )}
                        style={{ background: s }}
                      />
                    ))}
                  </div>
                </div>
                {cfg.mode !== "static" && cfg.mode !== "breathing" && <div className="mt-1 text-[11px] text-faint">{t("Bir renk seçmek modu \"Sabit renk\"e alır.")}</div>}
              </div>
              )}

              <div className={cx(cfg.mode === "off" && "opacity-50")}>
                <div className="mb-1.5 text-[13px] font-semibold">{t("Parlaklık")}</div>
                <div className="flex max-w-md items-center gap-4">
                  <input
                    type="range"
                    min={0}
                    max={maxB}
                    step={1}
                    value={Math.min(maxB, cfg.brightness)}
                    disabled={cfg.mode === "off"}
                    className="flex-1"
                    onChange={(e) => change({ brightness: Number(e.target.value) }, false)}
                  />
                  <span className="num w-12 text-right text-sm text-accent">
                    {Math.min(maxB, cfg.brightness)}/{maxB}
                  </span>
                </div>
              </div>

              {hasLightSpeed(cfg.mode, rgb?.kind) && (
                <div>
                  <div className="mb-1.5 text-[13px] font-semibold">{t("Hız")}</div>
                  <div className="flex max-w-md items-center gap-4">
                    <div className="flex-1">
                      <input
                        type="range"
                        min={1}
                        max={LIGHT_SPEED_MAX}
                        step={1}
                        value={speed}
                        className="w-full"
                        aria-label={t("Hız")}
                        onChange={(e) => change({ speed: Number(e.target.value) }, false)}
                      />
                      <div className="flex justify-between text-[11px] text-faint">
                        <span>{t("Yavaş@@ışık")}</span>
                        <span>{t("Hızlı@@ışık")}</span>
                      </div>
                    </div>
                    <span className="num w-12 self-start text-right text-sm text-accent">
                      {speed}/{LIGHT_SPEED_MAX}
                    </span>
                  </div>
                  {msi && cfg.mode === "rainbow" && (
                    <div className="mt-1 text-[11px] text-faint">{t("Bu denetleyicide gökkuşağının üç hızı var: 1-2 yavaş, 3 orta, 4-5 hızlı.")}</div>
                  )}
                </div>
              )}

              <div className="flex items-center gap-4">
                <Btn variant="primary" disabled={busy || stopsInvalid} onClick={() => void apply(cfg, true)}>
                  {t("Uygula")}
                </Btn>
                <span className="text-xs text-faint">{t("Ayar kaydedilir ve köprü her bağlandığında yeniden uygulanır.")}</span>
              </div>
            </Card>

            <LightScheduleCard />

            <Notice tone="accent">
              {msi
                ? t("MSI Center'ın Mystic Light servisi açıkken kendi efektini geri yazabilir; renkler gidip geliyorsa MSI Center'daki Mystic Light modülünü kaldırın. Ayar denetleyicinin kalıcı belleğine yazılmaz: bilgisayar kapanıp açılınca MSI Center'daki ayar döner, köprü bağlanınca bu ayar yeniden uygulanır. RAM ışıkları bu denetleyiciye bağlı değildir.")
                : board
                ? t("Gigabyte Control Center (GCC) açıkken kendi RGB efektini sürekli geri yazar; renkler gidip geliyorsa GCC'yi kapatın ya da içindeki RGB Fusion modülünü devre dışı bırakın. RAM ışıkları bu denetleyiciye bağlı değildir.")
                : t("Üreticinin Control Center uygulaması açıkken kendi renk ayarını geri yazabilir; renk kendiliğinden değişirse oradaki klavye efektini kapatın.")}
            </Notice>
          </>
        )}
        {/* The screens need no bridge. */}
        <BrightnessCard />
        <ColorModeCard />
      </div>
    </div>
  );
}
