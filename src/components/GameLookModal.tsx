import { useState } from "react";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { usePoll, useSettings } from "../lib/store";
import { FAN_PRESETS } from "../lib/format";
import type { BridgeState, Game, GameLook, RgbConfig, RgbMode } from "../lib/types";
import { LIGHT_SPEED_MAX, LIGHT_SPEED_NORMAL, hasLightSpeed } from "../lib/types";
import { Btn, Field, Modal, Select } from "./ui";

const LIGHT_MODES: { value: RgbMode | "keep"; label: string }[] = [
  { value: "keep", label: t("Her zamanki aydınlatma") },
  { value: "static", label: t("Sabit renk") },
  { value: "breathing", label: t("Nefes") },
  { value: "rainbow", label: t("Gökkuşağı") },
  { value: "temperature", label: t("Sıcaklığa göre") },
  { value: "off", label: t("Kapalı") },
];

const toHex = (r: number, g: number, b: number) => "#" + [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("");

/** A game's own fan preset and lighting, used while that game's session runs. */
export function GameLookModal({ game, onClose }: { game: Game; onClose: () => void }) {
  const [settings, update] = useSettings();
  const bridge = usePoll<BridgeState>(() => api.bridgeStatus(), null);
  const saved = settings?.gameLooks?.[game.id];
  const base: RgbConfig = settings?.rgb ?? { mode: "static", r: 0, g: 180, b: 255, brightness: 2 };
  const [fan, setFan] = useState(saved?.fanPreset ?? "none");
  const [rgb, setRgb] = useState<RgbConfig | null>(saved?.rgb ?? null);
  const maxB = Math.max(1, bridge.data?.rgb?.maxBrightness ?? 4);
  const shown = rgb ?? base;

  const save = () => {
    if (!settings) return;
    const looks = { ...(settings.gameLooks ?? {}) };
    const look: GameLook = { fanPreset: fan, rgb };
    if (fan === "none" && !rgb) delete looks[game.id];
    else looks[game.id] = look;
    update({ gameLooks: looks });
    onClose();
  };

  return (
    <Modal title={t("Oyun profili — {name}", { name: game.name })} onClose={onClose}>
      <p className="mb-3 text-xs leading-relaxed text-dim">
        {t("Bu ayarlar yalnızca bu oyun çalışırken (oyun modu oturumu sürerken) geçerlidir; oyun kapanınca her zamanki fan profili ve aydınlatma geri gelir. Fan ve aydınlatma için sensör köprüsü gerekir.")}
      </p>
      <Field label={t("Fan profili")} hint={t("“Genel oyun profili”, Sensörler sayfasındaki oyun sırası fan profilini kullanır.")}>
        <Select
          value={fan}
          onChange={setFan}
          className="w-44"
          options={[{ value: "none", label: t("Genel oyun profili") }, ...FAN_PRESETS.map((p) => ({ value: p.value, label: p.label }))]}
        />
      </Field>
      <Field label={t("Aydınlatma")}>
        <Select<RgbMode | "keep">
          value={rgb ? rgb.mode : "keep"}
          onChange={(m) => setRgb(m === "keep" ? null : { ...shown, mode: m })}
          className="w-44"
          options={LIGHT_MODES}
        />
      </Field>
      {rgb && (rgb.mode === "static" || rgb.mode === "breathing") && (
        <Field label={t("Renk")}>
          <input
            type="color"
            value={toHex(rgb.r, rgb.g, rgb.b)}
            onChange={(e) => {
              const h = e.target.value;
              setRgb({ ...rgb, r: parseInt(h.slice(1, 3), 16), g: parseInt(h.slice(3, 5), 16), b: parseInt(h.slice(5, 7), 16) });
            }}
            className="h-8 w-12 cursor-pointer rounded-lg border border-line2 bg-panel2 p-0.5"
            aria-label={t("Renk seç")}
          />
        </Field>
      )}
      {rgb && rgb.mode !== "off" && (
        <Field label={t("Parlaklık")}>
          <div className="flex items-center gap-3">
            <input type="range" min={0} max={maxB} step={1} value={Math.min(maxB, rgb.brightness)} onChange={(e) => setRgb({ ...rgb, brightness: Number(e.target.value) })} />
            <span className="num w-10 text-right text-sm text-accent">
              {Math.min(maxB, rgb.brightness)}/{maxB}
            </span>
          </div>
        </Field>
      )}
      {rgb && hasLightSpeed(rgb.mode, bridge.data?.rgb?.kind) && (
        <Field label={t("Hız")}>
          <div className="flex items-center gap-3">
            <input type="range" min={1} max={LIGHT_SPEED_MAX} step={1} value={rgb.speed ?? LIGHT_SPEED_NORMAL} onChange={(e) => setRgb({ ...rgb, speed: Number(e.target.value) })} />
            <span className="num w-10 text-right text-sm text-accent">
              {rgb.speed ?? LIGHT_SPEED_NORMAL}/{LIGHT_SPEED_MAX}
            </span>
          </div>
        </Field>
      )}
      <div className="mt-4 flex justify-end gap-2">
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
