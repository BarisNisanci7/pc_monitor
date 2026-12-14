import { useEffect, useRef, useState } from "react";
import { Keyboard, Lightbulb, Play } from "lucide-react";
import { api } from "../lib/api";
import { call, patchSettingsLocal, useLatest, usePoll, useSettings } from "../lib/store";
import type { BridgeState, RgbConfig, RgbMode } from "../lib/types";
import { Badge, Btn, Card, Empty, Input, Notice, PageHeader, Segmented, cx } from "../components/ui";

const SWATCHES = ["#ff0000", "#ff6a00", "#ffd000", "#35ff00", "#00ffc8", "#00b4ff", "#0040ff", "#8a2be2", "#ff00c8", "#ffffff"];

const MODES: { value: RgbMode; label: string; desc: string }[] = [
  { value: "static", label: "Sabit renk", desc: "Işıklar seçtiğiniz tek renkte yanar." },
  { value: "rainbow", label: "Gökkuşağı", desc: "Denetleyicinin kendi renk döngüsü efekti." },
  {
    value: "temperature",
    label: "Sıcaklığa göre",
    desc: "Renk, CPU ve GPU'dan sıcak olanı izler: serin → mavi, ılık → yeşil / sarı, sıcak → kırmızı.",
  },
  { value: "off", label: "Kapalı", desc: "Aydınlatma kapatılır." },
];

const clamp255 = (n: number) => Math.min(255, Math.max(0, Math.round(n) || 0));
const toHex = (r: number, g: number, b: number) => "#" + [r, g, b].map((v) => clamp255(v).toString(16).padStart(2, "0")).join("");
function fromHex(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Same blue → green → yellow → red ramp the backend uses for the temperature mode (preview only). */
function tempPreview(t: number | null): string {
  if (t == null) return "#00b4ff";
  const x = Math.min(1, Math.max(0, (t - 45) / 43));
  const hue = 220 - 220 * x;
  return `hsl(${hue.toFixed(0)} 100% 50%)`;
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
  const board = rgb?.kind === "rgb-fusion2";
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
    const ok = await call(api.rgbApply(c).then(() => true), announce ? "Aydınlatma uygulandı" : undefined);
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
    if (now) void apply(next);
    else timer.current = setTimeout(() => void apply(next), 90);
  };

  const setColor = (h: string, now: boolean) => {
    const c = fromHex(h);
    if (c) change({ r: c[0], g: c[1], b: c[2], ...(cfg.mode === "static" ? {} : { mode: "static" as RgbMode }) }, now);
  };

  const hotter = Math.max(latest?.cpu.tempC ?? -1, latest?.gpu?.tempC ?? -1);
  const previewColor = cfg.mode === "temperature" ? tempPreview(hotter < 0 ? null : hotter) : toHex(cfg.r, cfg.g, cfg.b);
  const previewLevel = cfg.mode === "off" ? 0 : cfg.brightness / maxB;
  const modeInfo = MODES.find((m) => m.value === cfg.mode);
  const running = bridge?.status === "running";

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title="Aydınlatma"
        sub={board ? "Anakart / kasa RGB aydınlatması (Gigabyte RGB Fusion 2)" : "Klavye ve anakart RGB aydınlatması"}
        right={
          <>
            {supported && <Badge tone="ok">{board ? rgb?.product || "RGB Fusion 2" : rgb?.kind ?? "RGB"}</Badge>}
            {!running && (
              <Btn variant="primary" disabled={bridge?.status === "starting"} onClick={() => void call(api.bridgeStart(settings?.bridgeElevated ?? true)).then(refresh)}>
                <Play /> {bridge?.status === "starting" ? "Başlatılıyor…" : "Sensör köprüsünü başlat"}
              </Btn>
            )}
          </>
        }
      />

      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0">
        {!running ? (
          <Card>
            <Empty>
              Aydınlatma yardımcı köprü üzerinden kontrol edilir. Köprüyü (yönetici olarak) başlatın; Windows UAC onayı sorulur.
              {bridge?.message ? <div className="mt-2 text-hot">{bridge.message}</div> : null}
            </Empty>
          </Card>
        ) : !supported ? (
          <Card>
            <Empty>
              Desteklenen bir aydınlatma aygıtı algılanmadı. Şimdilik Gigabyte / AORUS anakartların RGB Fusion 2 denetleyicisi, Uniwill / Tongfang
              kasalı dizüstülerin tek bölgeli RGB klavyeleri ve Clevo kasalı dizüstülerin bölgeli RGB klavyeleri destekleniyor.
              {!bridge?.elevated ? <div className="mt-2 text-warn">Köprü yönetici olarak çalışmıyor; EC'ye erişim için yönetici izni gerekir.</div> : null}
            </Empty>
          </Card>
        ) : (
          <>
            <Card title="Önizleme" icon={board ? <Lightbulb /> : <Keyboard />}>
              {board ? (
                <StripPreview color={previewColor} level={previewLevel} rainbow={cfg.mode === "rainbow"} />
              ) : (
                <KeyboardPreview color={previewColor} level={previewLevel} rainbow={cfg.mode === "rainbow"} />
              )}
            </Card>

            <Card title={board ? "Anakart / Kasa Aydınlatması" : "Klavye Aydınlatması"} icon={<Lightbulb />} bodyClass="flex flex-col gap-4">
              <div>
                <div className="mb-1.5 flex flex-wrap items-center gap-4">
                  <span className="text-[13px] font-semibold">Mod</span>
                  <Segmented<RgbMode> value={cfg.mode} onChange={(m) => change({ mode: m }, true)} options={MODES.map((m) => ({ value: m.value, label: m.label }))} />
                </div>
                <div className="text-xs text-dim">{modeInfo?.desc}</div>
                {cfg.mode === "temperature" && (
                  <div className="mt-2 flex items-center gap-2 text-xs text-dim">
                    <div className="h-2 w-48 rounded-full" style={{ background: "linear-gradient(90deg,#005aff,#00ff6e,#ffc800,#ff0000)" }} />
                    <span className="num">45°C → 88°C</span>
                    <span className="num ml-2" style={{ color: previewColor }}>
                      {hotter < 0 ? "sıcaklık verisi yok" : `şu an ${hotter.toFixed(0)}°C`}
                    </span>
                  </div>
                )}
              </div>

              <div className={cx(cfg.mode !== "static" && "opacity-50")}>
                <div className="mb-1.5 text-[13px] font-semibold">Renk</div>
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    type="color"
                    value={toHex(cfg.r, cfg.g, cfg.b)}
                    onChange={(e) => setColor(e.target.value, false)}
                    className="h-8 w-12 cursor-pointer rounded-lg border border-line2 bg-panel2 p-0.5"
                    aria-label="Renk seç"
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
                          toHex(cfg.r, cfg.g, cfg.b) === s && cfg.mode === "static" ? "border-white" : "border-line2",
                        )}
                        style={{ background: s }}
                      />
                    ))}
                  </div>
                </div>
                {cfg.mode !== "static" && <div className="mt-1 text-[11px] text-faint">Bir renk seçmek modu "Sabit renk"e alır.</div>}
              </div>

              <div className={cx(cfg.mode === "off" && "opacity-50")}>
                <div className="mb-1.5 text-[13px] font-semibold">Parlaklık</div>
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

              <div className="flex items-center gap-4">
                <Btn variant="primary" disabled={busy} onClick={() => void apply(cfg, true)}>
                  Uygula
                </Btn>
                <span className="text-xs text-faint">Ayar kaydedilir ve köprü her bağlandığında yeniden uygulanır.</span>
              </div>
            </Card>

            <Notice tone="accent">
              {board
                ? "Gigabyte Control Center (GCC) açıkken kendi RGB efektini sürekli geri yazar; renkler gidip geliyorsa GCC'yi kapatın ya da içindeki RGB Fusion modülünü devre dışı bırakın. RAM ışıkları bu denetleyiciye bağlı değildir."
                : "Üreticinin Control Center uygulaması açıkken kendi renk ayarını geri yazabilir; renk kendiliğinden değişirse oradaki klavye efektini kapatın."}
            </Notice>
          </>
        )}
      </div>
    </div>
  );
}
