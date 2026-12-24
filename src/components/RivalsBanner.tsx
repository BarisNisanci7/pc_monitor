import { useEffect, useState } from "react";
import { Layers, X } from "lucide-react";
import { api, events } from "../lib/api";
import { useEvent, useSettings } from "../lib/store";
import type { Rival } from "../lib/types";
import { Btn } from "./ui";
import { t } from "../lib/i18n";

function what(r: Rival): string {
  if (r.lights && r.fans) return t("{name} açık ve ışıklarla fanları o da yönetebiliyor.", { name: r.name });
  if (r.lights) return t("{name} açık ve ışıkları o da yönetebiliyor.", { name: r.name });
  return t("{name} açık ve fanları o da yönetebiliyor.", { name: r.name });
}

/** Says that another running program can change the lights or fans that PC Monitor drives. */
export function RivalsBanner() {
  const [list, setList] = useState<Rival[]>([]);
  const [settings, update] = useSettings();
  useEffect(() => {
    api.getRivals().then(setList).catch(() => {});
  }, []);
  useEvent(events.rivals, setList);

  const close = (id: string) => {
    setList((l) => l.filter((r) => r.id !== id));
    api.dismissRival(id).catch(() => {});
  };
  const ignore = (id: string) => {
    if (settings) update({ ignoredRivals: [...(settings.ignoredRivals ?? []).filter((x) => x !== id), id] });
    close(id);
  };
  return (
    <>
      {list.map((r) => (
        <div key={r.id} className="flex shrink-0 items-center gap-3 border-b border-warn/30 bg-warn/8 px-7 py-2.5 text-[13px]">
          <Layers className="size-4 shrink-0 text-warn" />
          <div className="min-w-0 flex-1">
            <span className="font-semibold text-text">{what(r)}</span>{" "}
            <span className="text-dim">{t("İki program birbirinin ayarını ezebilir. Yalnızca birini açık tutun.")}</span>
          </div>
          <Btn small variant="ghost" onClick={() => ignore(r.id)}>
            {t("Bu program için uyarma")}
          </Btn>
          <button type="button" aria-label={t("Kapat")} title={t("Kapat")} onClick={() => close(r.id)} className="cursor-pointer rounded-md p-1 text-faint hover:bg-panel2 hover:text-text">
            <X className="size-4" />
          </button>
        </div>
      ))}
    </>
  );
}
