import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { usePoll } from "../lib/store";
import type { BridgeState, RgbConfig, RgbMode } from "../lib/types";
import { LIGHT_SPEED_MAX, LIGHT_SPEED_NORMAL, hasLightSpeed } from "../lib/types";
import { Field, Select } from "./ui";

export const LIGHT_MODES: { value: RgbMode; label: string }[] = [
  { value: "static", label: t("Sabit renk") },
  { value: "breathing", label: t("Nefes") },
  { value: "rainbow", label: t("Gökkuşağı") },
  { value: "temperature", label: t("Sıcaklığa göre") },
  { value: "off", label: t("Kapalı") },
];

const toHex = (r: number, g: number, b: number) => "#" + [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("");

/** Lighting that belongs to something (a game, a profile); null = leave the lights alone. */
export function LightPicker({ value: rgb, onChange, usual, keepLabel }: { value: RgbConfig | null; onChange: (v: RgbConfig | null) => void; usual: RgbConfig | null | undefined; keepLabel: string }) {
  const bridge = usePoll<BridgeState>(() => api.bridgeStatus(), null);
  const maxB = Math.max(1, bridge.data?.rgb?.maxBrightness ?? 4);
  const shown: RgbConfig = rgb ?? usual ?? { mode: "static", r: 0, g: 180, b: 255, brightness: 2 };

  return (
    <>
      <Field label={t("Aydınlatma")}>
        <Select<RgbMode | "keep">
          value={rgb ? rgb.mode : "keep"}
          onChange={(m) => onChange(m === "keep" ? null : { ...shown, mode: m })}
          className="w-44"
          options={[{ value: "keep", label: keepLabel }, ...LIGHT_MODES]}
        />
      </Field>
      {rgb && (rgb.mode === "static" || rgb.mode === "breathing") && (
        <Field label={t("Renk")}>
          <input
            type="color"
            value={toHex(rgb.r, rgb.g, rgb.b)}
            onChange={(e) => {
              const h = e.target.value;
              onChange({ ...rgb, r: parseInt(h.slice(1, 3), 16), g: parseInt(h.slice(3, 5), 16), b: parseInt(h.slice(5, 7), 16) });
            }}
            className="h-8 w-12 cursor-pointer rounded-lg border border-line2 bg-panel2 p-0.5"
            aria-label={t("Renk seç")}
          />
        </Field>
      )}
      {rgb && rgb.mode !== "off" && (
        <Field label={t("Parlaklık")}>
          <div className="flex items-center gap-3">
            <input type="range" min={0} max={maxB} step={1} value={Math.min(maxB, rgb.brightness)} onChange={(e) => onChange({ ...rgb, brightness: Number(e.target.value) })} />
            <span className="num w-10 text-right text-sm text-accent">
              {Math.min(maxB, rgb.brightness)}/{maxB}
            </span>
          </div>
        </Field>
      )}
      {rgb && hasLightSpeed(rgb.mode, bridge.data?.rgb?.kind) && (
        <Field label={t("Hız")}>
          <div className="flex items-center gap-3">
            <input type="range" min={1} max={LIGHT_SPEED_MAX} step={1} value={rgb.speed ?? LIGHT_SPEED_NORMAL} onChange={(e) => onChange({ ...rgb, speed: Number(e.target.value) })} />
            <span className="num w-10 text-right text-sm text-accent">
              {rgb.speed ?? LIGHT_SPEED_NORMAL}/{LIGHT_SPEED_MAX}
            </span>
          </div>
        </Field>
      )}
    </>
  );
}
