import { useEffect, useState } from "react";
import { MonitorPlay, X } from "lucide-react";
import { api, events } from "../lib/api";
import { useEvent } from "../lib/store";
import { t } from "../lib/i18n";

/** Says that a game's exclusive fullscreen hides the OSD, until it is closed or the game goes borderless. */
export function OsdBlockedBanner() {
  const [game, setGame] = useState<string | null>(null);
  useEffect(() => {
    api.getOsdBlocked().then(setGame).catch(() => {});
  }, []);
  useEvent(events.osdBlocked, setGame);
  if (!game) return null;

  const close = () => {
    setGame(null);
    api.dismissOsdBlocked().catch(() => {});
  };
  return (
    <div className="flex shrink-0 items-center gap-3 border-b border-warn/30 bg-warn/8 px-7 py-2.5 text-[13px]">
      <MonitorPlay className="size-4 shrink-0 text-warn" />
      <div className="min-w-0 flex-1">
        <span className="font-semibold text-text">{t("Oyun içi gösterge {game} üzerinde görünmüyor.", { game })}</span>{" "}
        <span className="text-dim">{t("Oyun tam ekran modunda çalışıyor. Görüntü ayarlarından Çerçevesiz modu seçin.")}</span>
      </div>
      <button type="button" aria-label={t("Kapat")} title={t("Kapat")} onClick={close} className="cursor-pointer rounded-md p-1 text-faint hover:bg-panel2 hover:text-text">
        <X className="size-4" />
      </button>
    </div>
  );
}
