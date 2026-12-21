import { ExternalLink, PackageCheck } from "lucide-react";
import { api, errText } from "../lib/api";
import { locale, t, tb } from "../lib/i18n";
import { toast, usePoll } from "../lib/store";
import { DASH } from "../lib/format";
import type { DriverInfo, FirmwareInfo } from "../lib/types";
import { Badge, Btn, Card, Empty } from "./ui";

const CATEGORY: Record<string, string> = {
  gpu: t("Ekran kartı"),
  net: t("Ağ"),
  audio: t("Ses"),
  bluetooth: "Bluetooth",
  storage: t("Depolama"),
  chipset: t("Yonga seti"),
};
const ORDER = ["gpu", "chipset", "net", "audio", "bluetooth", "storage"];

function age(date: string | null): { text: string; old: boolean } {
  if (!date) return { text: t("Tarih yok"), old: false };
  const months = Math.floor((Date.now() - new Date(date).getTime()) / (30.44 * 86_400_000));
  const d = new Date(date).toLocaleDateString(locale());
  if (months < 1) return { text: t("{d} · bu ay", { d }), old: false };
  if (months < 24) return { text: t("{d} · {n} ay önce", { d, n: months }), old: false };
  return { text: t("{d} · {n} yıl önce", { d, n: Math.floor(months / 12) }), old: true };
}

const open = (url: string) => api.openVendorPage(url).catch((e) => toast(t("Sayfa açılamadı:") + " " + errText(e), "error"));

function DriverRow({ d }: { d: DriverInfo }) {
  const a = age(d.date);
  // Windows' own inbox drivers carry a 2006 placeholder date; their age says nothing.
  const inbox = d.provider.toLowerCase() === "microsoft" || d.date === "2006-06-21";
  return (
    <div className="grid grid-cols-[1fr_auto] items-center gap-x-3 gap-y-0.5 border-b border-line/50 py-2 text-[13px] last:border-0">
      <div className="min-w-0">
        <span className="font-medium">{d.device}</span>
        {d.count > 1 && <span className="ml-1.5 text-[11px] text-faint">{t("+{n} aygıt", { n: d.count - 1 })}</span>}
      </div>
      <div className="row-span-2 flex items-center gap-2">
        {d.updateUrl && (
          <Btn small variant="ghost" onClick={() => open(d.updateUrl!)} title={t("Üreticinin sürücü sayfasını aç")}>
            <ExternalLink /> {t("Güncelle")}
          </Btn>
        )}
      </div>
      <div className="num flex flex-wrap gap-x-3 text-xs text-dim">
        <span>{d.version || DASH}</span>
        <span>{d.provider}</span>
        <span className={a.old && !inbox ? "text-warn" : "text-faint"}>{inbox ? t("Windows sürücüsü") : a.text}</span>
      </div>
    </div>
  );
}

/** BIOS and device driver versions, with links to the vendors' download pages. */
export function DriversCard() {
  const fw = usePoll<FirmwareInfo>(() => api.getFirmware(), null);
  const f = fw.data;
  const groups = ORDER.map((c) => [c, (f?.drivers ?? []).filter((d) => d.category === c)] as const).filter(([, list]) => list.length);
  const bios = f ? age(f.biosDate) : null;

  return (
    <Card title={t("Sürücüler ve BIOS")} icon={<PackageCheck />} className="col-span-12" bodyClass="flex flex-col gap-4">
      {!f ? (
        <Empty>{fw.error ? tb(fw.error) : t("Okunuyor…")}</Empty>
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-3 rounded-xl border border-line bg-panel2 px-4 py-3">
            <div className="min-w-0">
              <div className="text-[11px] text-faint">BIOS</div>
              <div className="num text-[13px] font-medium">
                {f.biosVersion || DASH} <span className="font-normal text-dim">· {f.biosVendor}</span>
              </div>
              <div className={bios?.old ? "text-xs text-warn" : "text-xs text-faint"}>{bios?.text}</div>
            </div>
            {f.supportUrl && (
              <Btn small className="ml-auto" onClick={() => open(f.supportUrl!)} title={t("{vendor} destek sayfası", { vendor: f.systemVendor })}>
                <ExternalLink /> {t("{vendor} destek sayfası", { vendor: f.systemVendor })}
              </Btn>
            )}
          </div>
          <div className="grid grid-cols-1 gap-x-8 gap-y-3 xl:grid-cols-2">
            {groups.map(([cat, list]) => (
              <div key={cat}>
                <div className="mb-1 flex items-center gap-2">
                  <span className="text-xs font-medium text-dim">{CATEGORY[cat] ?? cat}</span>
                  <Badge>{list.length}</Badge>
                </div>
                {list.map((d) => (
                  <DriverRow key={d.device + d.version} d={d} />
                ))}
              </div>
            ))}
          </div>
          <p className="text-[11px] leading-snug text-faint">
            {t("BIOS ve yonga seti için en güvenli kaynak bilgisayar üreticisinin destek sayfasıdır; ekran kartı, Wi-Fi ve Bluetooth sürücüleri yonga üreticisinden de güncellenebilir. Uygulama hiçbir şeyi kendisi indirmez.")}
          </p>
        </>
      )}
    </Card>
  );
}
