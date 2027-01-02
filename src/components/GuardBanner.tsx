import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { Fan, Flame, X } from "lucide-react";
import { api, events } from "../lib/api";
import { call, useEvent, useSettings } from "../lib/store";
import type { GuardView } from "../lib/types";
import { Btn } from "./ui";
import { t, tb } from "../lib/i18n";

const QUIET: GuardView = { stopped: [], boosting: null, shuttingDown: false };

function Row({ icon, title, text, children }: { icon: ReactNode; title: string; text: string; children?: ReactNode }) {
  return (
    <div role="alert" className="flex shrink-0 items-center gap-3 border-b border-hot/40 bg-hot/10 px-7 py-2.5 text-[13px]">
      <span className="shrink-0 text-hot [&>svg]:size-4">{icon}</span>
      <div className="min-w-0 flex-1">
        <span className="font-semibold text-text">{title}</span> <span className="text-dim">{text}</span>
      </div>
      {children}
    </div>
  );
}

/** What the cooling guard is warning about. */
export function useGuard(): [GuardView, (change: (v: GuardView) => GuardView) => void] {
  const [view, setView] = useState<GuardView>(QUIET);
  useEffect(() => {
    api.getGuard().then(setView).catch(() => {});
  }, []);
  useEvent(events.guard, setView);
  return [view, setView];
}

/** Stopped fans and pumps, fans at full speed because of critical heat, and a shutdown that can still be cancelled. */
export function GuardBanner() {
  const [view, setView] = useGuard();
  const [settings, update] = useSettings();

  const close = (id: string) => {
    setView((v) => ({ ...v, stopped: v.stopped.filter((f) => f.id !== id) }));
    api.closeFanWarning(id).catch(() => {});
  };
  const ignore = (id: string) => {
    if (settings) update({ guard: { ...settings.guard, ignoredFans: [...settings.guard.ignoredFans.filter((x) => x !== id), id] } });
    close(id);
  };
  return (
    <>
      {view.shuttingDown && (
        <Row icon={<Flame />} title={t("Bilgisayar birazdan kapanacak.")} text={t("Sıcaklık hâlâ kritik. Açık işlerinizi kaydedin.")}>
          <Btn small variant="danger" onClick={() => void call(api.cancelHeatShutdown(), t("Kapatma iptal edildi"))}>
            {t("Kapatmayı iptal et")}
          </Btn>
        </Row>
      )}
      {view.boosting && (
        <Row
          icon={<Flame />}
          title={view.boosting === "cpu" ? t("İşlemci kritik sıcaklıkta: bütün fanlar %100'de.") : t("Ekran kartı kritik sıcaklıkta: bütün fanlar %100'de.")}
          text={t("Soğuyunca fanlar önceki ayarına döner.")}
        />
      )}
      {view.stopped.map((f) => (
        <Row
          key={f.id}
          icon={<Fan />}
          title={t("{name} dönmüyor.", { name: tb(f.name) })}
          text={f.pump ? t("Sıvı soğutma durmuş olabilir. İşinizi kaydedip bilgisayarı kapatın.") : t("Dönüyordu ve durdu. Kablosunu ve bir şeye takılıp takılmadığını kontrol edin.")}
        >
          <Btn small variant="ghost" onClick={() => ignore(f.id)}>
            {t("Bu fan için uyarma")}
          </Btn>
          <button type="button" aria-label={t("Kapat")} title={t("Kapat")} onClick={() => close(f.id)} className="cursor-pointer rounded-md p-1 text-faint hover:bg-panel2 hover:text-text">
            <X className="size-4" />
          </button>
        </Row>
      ))}
    </>
  );
}
