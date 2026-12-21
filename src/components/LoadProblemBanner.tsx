import { useEffect, useState } from "react";
import { AlertTriangle, X } from "lucide-react";
import { api } from "../lib/api";
import type { LoadProblem } from "../lib/types";
import { t } from "../lib/i18n";

function what(file: string): string {
  if (file === "fan_curves.json") return t("Fan eğrileri");
  if (file === "manual_games.json") return t("Elle eklenen oyunlar");
  return t("Ayarlar");
}

/** Says when a settings file was unreadable at startup, and what was done about it. */
export function LoadProblemBanner() {
  const [problems, setProblems] = useState<LoadProblem[]>([]);
  useEffect(() => {
    api.getLoadProblems().then(setProblems).catch(() => {});
  }, []);
  if (problems.length === 0) return null;

  const close = () => {
    setProblems([]);
    api.dismissLoadProblems().catch(() => {});
  };
  return (
    <div className="flex shrink-0 items-start gap-3 border-b border-warn/30 bg-warn/8 px-7 py-2.5 text-[13px]">
      <AlertTriangle className="mt-0.5 size-4 shrink-0 text-warn" />
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        {problems.map((p) => (
          <div key={p.file}>
            <span className="font-semibold text-text">{t("{what}: dosya bozulmuş.", { what: what(p.file) })}</span>{" "}
            <span className="text-dim">
              {p.restored ? t("Son yedek geri yüklendi.") : t("Sağlam yedek yok, varsayılanlarla açıldı.")}
              {p.savedAs && <span className="break-all"> {t("Bozuk dosya saklandı: {path}", { path: p.savedAs })}</span>}
            </span>
          </div>
        ))}
      </div>
      <button type="button" aria-label={t("Kapat")} title={t("Kapat")} onClick={close} className="cursor-pointer rounded-md p-1 text-faint hover:bg-panel2 hover:text-text">
        <X className="size-4" />
      </button>
    </div>
  );
}
