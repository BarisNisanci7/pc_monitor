import { useState } from "react";
import { t } from "../lib/i18n";
import { useSettings } from "../lib/store";
import { FAN_PRESETS } from "../lib/format";
import type { Game, GameLook, RgbConfig } from "../lib/types";
import { LightPicker } from "./LightPicker";
import { Btn, Field, Modal, Notice, Select } from "./ui";

/** A game's own fan preset and lighting, used while that game's session runs. */
export function GameLookModal({ game, onClose }: { game: Game; onClose: () => void }) {
  const [settings, update] = useSettings();
  const saved = settings?.gameLooks?.[game.id];
  const [fan, setFan] = useState(saved?.fanPreset ?? "none");
  const [rgb, setRgb] = useState<RgbConfig | null>(saved?.rgb ?? null);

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
      {settings && !settings.autoOptimize && (
        <div className="mb-3">
          <Notice>{t("Otomatik oyun modu kapalı; oyun profilleri şu an uygulanmıyor. Oyunlar sayfasındaki Oyun modu bölümünden açabilirsin.")}</Notice>
        </div>
      )}
      <Field label={t("Fan profili")} hint={t("“Genel oyun profili”, Sensörler sayfasındaki oyun sırası fan profilini kullanır.")}>
        <Select
          value={fan}
          onChange={setFan}
          className="w-44"
          options={[{ value: "none", label: t("Genel oyun profili") }, ...FAN_PRESETS.map((p) => ({ value: p.value, label: p.label }))]}
        />
      </Field>
      <LightPicker value={rgb} onChange={setRgb} usual={settings?.rgb} keepLabel={t("Her zamanki aydınlatma")} />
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
