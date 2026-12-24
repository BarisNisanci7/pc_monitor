import { useEffect } from "react";
import { Download, X } from "lucide-react";
import { api, errText } from "../lib/api";
import { checkForUpdate, dismissUpdate, installUpdate, toast, useSettings, useUpdate } from "../lib/store";
import { Btn } from "./ui";
import { t } from "../lib/i18n";

const FIRST_CHECK_MS = 8_000;
const RECHECK_MS = 12 * 60 * 60 * 1000; // the app lives in the tray for days

/** Checks GitHub for a newer release (when enabled) and shows a strip above the page. */
export function UpdateBanner() {
  const [settings, update] = useSettings();
  const u = useUpdate();
  const enabled = settings?.checkUpdates ?? false;

  useEffect(() => {
    if (!enabled) return;
    const first = window.setTimeout(() => void checkForUpdate(), FIRST_CHECK_MS);
    const again = window.setInterval(() => void checkForUpdate(), RECHECK_MS);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(again);
    };
  }, [enabled]);

  // After an update the app starts by itself; say how it went.
  useEffect(() => {
    api
      .takeUpdateOutcome()
      .then((o) => {
        if (!o) return;
        if (o.ok) toast(t("PC Monitor {version} kuruldu.", { version: o.version }), "ok");
        else toast(t("{version} kurulamadı. İndirme sayfasından elle kurabilirsiniz.", { version: o.version }), "error");
      })
      .catch(() => {});
  }, []);

  const info = u.info;
  if (!settings || !info || u.dismissed || settings.skippedUpdate === info.version) return null;

  const busy = u.installing != null;
  const open = () => api.openReleasePage(info.url).catch((e) => toast(t("Sayfa açılamadı: {err}", { err: errText(e) }), "error"));

  return (
    <div className="flex shrink-0 items-center gap-3 border-b border-accent/25 bg-accent/8 px-7 py-2.5 text-[13px]">
      <Download className="size-4 shrink-0 text-accent" />
      <div className="min-w-0 flex-1">
        <span className="font-semibold text-text">{t("PC Monitor {version} çıktı.", { version: info.version })}</span>{" "}
        <span className="text-dim">
          {busy
            ? t("İndirme bitince uygulama kapanır, yeni sürüm kurulur ve kendiliğinden açılır.")
            : info.installMb != null
              ? t("Kullandığın sürüm {current}. Güncelleme ayarlarını korur.", { current: info.current })
              : t("Kullandığın sürüm {current}. Sürüm notları ve kurulum dosyası GitHub sayfasında.", { current: info.current })}
        </span>
      </div>
      {info.installMb != null && (
        <Btn small variant="primary" disabled={busy} onClick={() => void installUpdate()}>
          {u.installing == null
            ? t("İndir ve kur ({mb} MB)", { mb: info.installMb.toFixed(1) })
            : u.installing < 100
              ? t("İndiriliyor… {p}", { p: t("%{p}", { p: u.installing }) })
              : t("Kuruluyor…")}
        </Btn>
      )}
      <Btn small variant={info.installMb != null ? "ghost" : "primary"} disabled={busy} onClick={open}>
        {info.installMb != null ? t("Sürüm notları") : t("İndirme sayfasını aç")}
      </Btn>
      <Btn small variant="ghost" disabled={busy} onClick={() => update({ skippedUpdate: info.version })}>
        {t("Bu sürümü atla")}
      </Btn>
      <button type="button" aria-label={t("Kapat")} title={t("Sonra hatırlat")} onClick={dismissUpdate} className="cursor-pointer rounded-md p-1 text-faint hover:bg-panel2 hover:text-text">
        <X className="size-4" />
      </button>
    </div>
  );
}
