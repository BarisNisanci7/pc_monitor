import type { ReactNode } from "react";
import { Play } from "lucide-react";
import { t, tb } from "../lib/i18n";
import { startBridge, useBridge, useBridgeApproval, useHardware, useSettings } from "../lib/store";
import type { BridgeStatus } from "../lib/types";
import { Btn, cx } from "./ui";

const DOT: Record<BridgeStatus, string> = { running: "bg-ok", starting: "bg-warn", stopped: "bg-faint", error: "bg-hot", missing: "bg-hot" };

/** Starts the sensor bridge; gone while it runs or cannot be started. */
export function StartBridge({ className }: { className?: string }) {
  const b = useBridge();
  if (!b || b.status === "running" || b.status === "missing") return null;
  const starting = b.status === "starting";
  return (
    <Btn variant="primary" className={className} disabled={starting} onClick={startBridge}>
      <Play /> {starting ? t("Başlatılıyor…") : t("Sensör köprüsünü başlat")}
    </Btn>
  );
}

/** In place of something that only the sensor bridge can show: why it is empty and the way out. */
export function NeedsBridge({ children }: { children: ReactNode }) {
  const b = useBridge();
  const [settings] = useSettings();
  const approval = useBridgeApproval();
  const hw = useHardware();
  const asks = b && b.status !== "missing" && settings?.bridgeElevated && approval !== "on" && !hw?.isAdmin;
  return (
    <div className="flex flex-col items-center gap-4 px-4 py-8 text-center text-[13px] leading-relaxed text-dim">
      <p>
        {children} {asks && t("Başlatırken Windows onay ister.")}
      </p>
      <StartBridge />
      {b?.message && <p className="text-hot">{tb(b.message)}</p>}
    </div>
  );
}

/** The bridge on every page: whether it runs, what went wrong, and the button that starts it. */
export function BridgeRow({ onOpen }: { onOpen: () => void }) {
  const b = useBridge();
  if (!b) return null;
  const { status } = b;
  const limited = status === "running" && !b.elevated;
  return (
    <div className="flex flex-col gap-1 border-t border-line pt-2.5 text-xs">
      <div className="flex min-h-6 items-center gap-2">
        <span className={cx("size-2 shrink-0 rounded-full", limited ? "bg-warn" : DOT[status])} />
        <button type="button" onClick={onOpen} title={t("Sensörler & Fanlar sayfasını aç")} className="min-w-0 cursor-pointer truncate text-left font-medium text-dim hover:text-text">
          {t("Sensör köprüsü")}
        </button>
        {status === "running" || status === "starting" ? (
          <span
            className={cx("ml-auto shrink-0", limited ? "text-warn" : "text-faint")}
            title={limited ? t("Yönetici olarak çalışmıyor; fan kontrolü, FPS ve uygulama trafiği olmayabilir.") : undefined}
          >
            {limited ? t("Kısıtlı") : status === "running" ? t("Çalışıyor") : t("Başlatılıyor…")}
          </span>
        ) : (
          status !== "missing" && (
            <Btn small className="ml-auto h-6! px-2! text-accent!" aria-label={t("Sensör köprüsünü başlat")} title={t("Sıcaklık, fan ve FPS için gerekir")} onClick={startBridge}>
              {t("Başlat")}
            </Btn>
          )
        )}
      </div>
      {b.message && <p className="text-[11px] leading-snug text-hot">{tb(b.message)}</p>}
    </div>
  );
}
