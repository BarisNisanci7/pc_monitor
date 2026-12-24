import { useEffect, useState } from "react";
import { Sun } from "lucide-react";
import { api, events } from "../lib/api";
import { t } from "../lib/i18n";
import { call, toast, useEvent } from "../lib/store";
import type { BrightnessView } from "../lib/types";
import { Card } from "./ui";

/** What is known of the monitors. `ask`: have them read again now and whenever the window is
 *  returned to, because their own buttons change the brightness too. */
export function useBrightness(ask: boolean): BrightnessView {
  const [view, setView] = useState<BrightnessView>({ screens: [], others: 0, failed: [], busy: false });
  useEvent(events.brightness, setView);
  useEffect(() => {
    api.getBrightness().then(setView).catch(() => {});
    if (!ask) return;
    const read = () => void api.rereadBrightness().catch(() => {});
    read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [ask]);
  return view;
}

export function BrightnessSlider({ name, value, onChange }: { name: string; value: number; onChange: (v: number) => void }) {
  return (
    <div className="flex items-center gap-4 py-1.5">
      <span className="w-40 shrink-0 truncate text-[13px]" title={name}>
        {name}
      </span>
      <input type="range" min={0} max={100} step={1} value={value} className="min-w-0 flex-1" aria-label={t("{name} parlaklığı", { name })} onChange={(e) => onChange(Number(e.target.value))} />
      <span className="num w-12 shrink-0 text-right text-sm text-accent">{t("%{n}", { n: value })}</span>
    </div>
  );
}

/** The brightness of each monitor that can be told (DDC/CI). */
export function BrightnessCard() {
  const view = useBrightness(true);
  // What the slider was moved to; the monitor needs a moment to follow.
  const [own, setOwn] = useState<Record<string, number>>({});
  useEffect(() => {
    if (!view.busy) setOwn({});
  }, [view]);
  if (!view.screens.length) return null;

  return (
    <Card title={t("Monitör parlaklığı")} icon={<Sun />}>
      <div className="max-w-2xl">
        {view.screens.map((s) => (
          <BrightnessSlider
            key={s.key}
            name={s.name}
            value={own[s.key] ?? s.percent}
            onChange={(v) => {
              setOwn((o) => ({ ...o, [s.key]: v }));
              void call(api.setBrightness(s.key, v));
            }}
          />
        ))}
      </div>
      <p className="mt-3 text-[11px] leading-snug text-faint">
        {t("Monitörün kendi menüsündeki parlaklıktır ve monitörde kalır. HDR ya da otomatik parlaklık açıkken bazı monitörler değişikliği kabul etmez.")}
        {view.others > 0 && " " + t("Listede olmayan ekran uzaktan ayarı desteklemiyor ya da menüsünde DDC/CI kapalı.")}
      </p>
    </Card>
  );
}

/** Says on any page that a monitor did not follow; the change may come from a quick profile. */
export function BrightnessTrouble() {
  useEvent(events.brightness, (v) => {
    if (v.failed.length) toast(t("Parlaklık değiştirilemedi: {names}. Monitör HDR ya da otomatik parlaklık kipinde olabilir.", { names: v.failed.join(", ") }), "error");
  });
  return null;
}
