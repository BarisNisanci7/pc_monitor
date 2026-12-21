import { useState } from "react";
import { MonitorCog } from "lucide-react";
import { api, events } from "../lib/api";
import { t, tb } from "../lib/i18n";
import { useEvent, usePoll, useSettings } from "../lib/store";
import type { ColorModeStatus, DisplayColorMode } from "../lib/types";
import { Card, cx } from "./ui";

const MODES: { value: DisplayColorMode; label: string; desc: string; swatch: string }[] = [
  { value: "standard", label: t("Standart"), desc: t("Ekranın kendi renkleri"), swatch: "rgb(255,255,255)" },
  { value: "reading", label: t("Okuma"), desc: t("Biraz daha az mavi ışık"), swatch: "rgb(255,240,209)" },
  { value: "warm", label: t("Sıcak@@renk"), desc: t("Akşam kullanımı için"), swatch: "rgb(255,219,173)" },
  { value: "night", label: t("Gece"), desc: t("En sıcak ton"), swatch: "rgb(255,189,122)" },
];

/** Screen colour temperature through the display gamma ramp. */
export function ColorModeCard() {
  const [settings, update] = useSettings();
  const polled = usePoll<ColorModeStatus>(() => api.getColorMode(), 5000);
  const [live, setLive] = useState<ColorModeStatus | null>(null);
  useEvent(events.colorMode, setLive);
  const status = live ?? polled.data;
  if (!settings) return null;
  const mode = settings.displayColorMode ?? "standard";

  return (
    <Card title={t("Ekran renk modu")} icon={<MonitorCog />}>
      <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
        {MODES.map((m) => (
          <button
            key={m.value}
            onClick={() => update({ displayColorMode: m.value })}
            className={cx(
              "flex items-center gap-2.5 rounded-xl border px-3 py-2.5 text-left transition",
              mode === m.value ? "border-accent bg-accent/10" : "border-line2 bg-panel2 hover:border-line2 hover:bg-panel2/70",
            )}
          >
            <span className="size-5 shrink-0 rounded-full border border-line2" style={{ background: m.swatch }} />
            <span className="min-w-0">
              <span className="block text-[13px] font-medium">{m.label}</span>
              <span className="block truncate text-[11px] text-faint">{m.desc}</span>
            </span>
          </button>
        ))}
      </div>
      {status?.error && mode !== "standard" && <div className="mt-2 text-xs text-warn">{tb(status.error)}</div>}
      {status && !status.error && status.mode === mode && mode !== "standard" && status.strength > 0 && status.strength < 1 && (
        <div className="mt-2 text-xs text-dim">{t("Windows bu tonu yalnızca %{p} güçte kabul etti.", { p: Math.round(status.strength * 100) })}</div>
      )}
      <p className="mt-3 text-[11px] leading-snug text-faint">
        {t("Tüm ekranlara uygulanır, uygulama kapanınca standarda döner. Windows'un Gece ışığı ile birlikte kullanılırsa etkiler üst üste biner. Uyku ya da çözünürlük değişikliğinden sonra birkaç saniye içinde yeniden uygulanır.")}
      </p>
    </Card>
  );
}
