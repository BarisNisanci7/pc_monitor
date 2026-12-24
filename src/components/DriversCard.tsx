import { ExternalLink } from "lucide-react";
import { api, errText } from "../lib/api";
import { locale, t, tb } from "../lib/i18n";
import { toast, usePoll } from "../lib/store";
import { DASH } from "../lib/format";
import type { DriverInfo, FirmwareInfo } from "../lib/types";
import { Group, Row } from "./SettingsRows";
import { Btn, Empty } from "./ui";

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
    <Row
      label={
        <>
          <span className="font-medium">{d.device}</span>
          {d.count > 1 && <span className="ml-1.5 text-[11px] text-faint">{t("+{n} aygıt", { n: d.count - 1 })}</span>}
        </>
      }
      hint={
        <span className="num flex flex-wrap gap-x-3">
          <span>{d.version || DASH}</span>
          <span>{d.provider}</span>
          <span className={a.old && !inbox ? "text-warn" : "text-faint"}>{inbox ? t("Windows sürücüsü") : a.text}</span>
        </span>
      }
    >
      {d.updateUrl && (
        <Btn small variant="ghost" onClick={() => open(d.updateUrl!)} title={t("Üreticinin sürücü sayfasını aç")}>
          <ExternalLink /> {t("Güncelle")}
        </Btn>
      )}
    </Row>
  );
}

export const useFirmware = () => usePoll<FirmwareInfo>(() => api.getFirmware(), null);

/** BIOS and device driver versions, with links to the vendors' download pages. */
export function DriversCard({ firmware: { data: f, error } }: { firmware: ReturnType<typeof useFirmware> }) {
  if (!f)
    return (
      <Group>
        <Empty>{error ? tb(error) : t("Okunuyor…")}</Empty>
      </Group>
    );
  const groups = ORDER.map((c) => [c, f.drivers.filter((d) => d.category === c)] as const).filter(([, list]) => list.length);
  const bios = age(f.biosDate);
  return (
    <>
      <Group
        title="BIOS"
        note={t("BIOS ve yonga seti için en güvenli kaynak bilgisayar üreticisinin destek sayfasıdır; ekran kartı, Wi-Fi ve Bluetooth sürücüleri yonga üreticisinden de güncellenebilir. Uygulama hiçbir şeyi kendisi indirmez.")}
      >
        <Row
          label={<span className="num font-medium">{f.biosVersion || DASH}</span>}
          hint={
            <span className="num flex flex-wrap gap-x-3">
              <span>{f.biosVendor}</span>
              <span className={bios.old ? "text-warn" : "text-faint"}>{bios.text}</span>
            </span>
          }
        >
          {f.supportUrl && (
            <Btn small onClick={() => open(f.supportUrl!)} title={t("{vendor} destek sayfası", { vendor: f.systemVendor })}>
              <ExternalLink /> {t("Destek sayfası")}
            </Btn>
          )}
        </Row>
      </Group>
      {groups.map(([cat, list]) => (
        <Group key={cat} title={CATEGORY[cat] ?? cat}>
          {list.map((d) => (
            <DriverRow key={d.device + d.version} d={d} />
          ))}
        </Group>
      ))}
    </>
  );
}
