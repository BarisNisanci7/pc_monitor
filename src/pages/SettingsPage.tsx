import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Archive, Bell, Command, Keyboard, PlugZap, Settings as SettingsIcon, ShieldAlert } from "lucide-react";
import { t, tb } from "../lib/i18n";
import { api } from "../lib/api";
import { call, checkForUpdate, useHardware, useSettings, useUpdate } from "../lib/store";
import { Btn, Empty, PageHeader, cx } from "../components/ui";
import { Group, NumberRow, Row, SwitchRow } from "../components/SettingsRows";
import { PowerSourceCard } from "../components/PowerSourceCard";
import { CoolingGuardCard } from "../components/CoolingGuardCard";
import { ShortcutsCard } from "../components/ShortcutsCard";
import { KeysCard } from "../components/KeysCard";
import { BackupCard } from "../components/BackupCard";

type SectionId = "general" | "alerts" | "guard" | "shortcuts" | "keys" | "power" | "backup";

const SECTIONS: { id: SectionId; label: string; icon: ReactNode; body: () => ReactNode }[] = [
  { id: "general", label: t("Genel"), icon: <SettingsIcon />, body: () => <General /> },
  { id: "alerts", label: t("Bildirimler"), icon: <Bell />, body: () => <Alerts /> },
  { id: "guard", label: t("Soğutma Koruması"), icon: <ShieldAlert />, body: () => <CoolingGuardCard /> },
  { id: "shortcuts", label: t("Kısayollar"), icon: <Command />, body: () => <ShortcutsCard /> },
  { id: "keys", label: t("Makrolar ve Tuşlar"), icon: <Keyboard />, body: () => <KeysCard /> },
  { id: "power", label: t("Güç Kaynağı"), icon: <PlugZap />, body: () => <PowerSourceCard /> },
  { id: "backup", label: t("Yedek ve Hakkında"), icon: <Archive />, body: () => <BackupAndAbout /> },
];

const SECTION_KEY = "pcm.settingsSection";

function loadSection(): SectionId {
  try {
    const s = localStorage.getItem(SECTION_KEY);
    return SECTIONS.find((x) => x.id === s)?.id ?? "general";
  } catch {
    return "general";
  }
}

export default function SettingsPage() {
  const [settings] = useSettings();
  const hw = useHardware();
  const [chosen, setChosen] = useState(loadSection);

  if (!settings)
    return (
      <div className="flex h-full flex-col">
        <PageHeader title={t("Ayarlar")} />
        <Empty>{t("Ayarlar yüklenemedi (arka uç çalışmıyor olabilir).")}</Empty>
      </div>
    );

  // The power source only matters on a laptop.
  const sections = SECTIONS.filter((s) => s.id !== "power" || hw?.isLaptop);
  const section = sections.find((s) => s.id === chosen) ?? sections[0];
  const choose = (id: SectionId) => {
    setChosen(id);
    try {
      localStorage.setItem(SECTION_KEY, id);
    } catch {
      /* ignore */
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader title={t("Ayarlar")} sub={t("Değişiklikler anında kaydedilir")} />
      <div className="flex min-h-0 flex-1 gap-7">
        <nav aria-label={t("Ayarlar")} className="flex w-48 shrink-0 flex-col gap-0.5 overflow-auto">
          {sections.map((s) => {
            const active = s === section;
            return (
              <button
                key={s.id}
                type="button"
                aria-current={active ? "true" : undefined}
                onClick={() => choose(s.id)}
                className={cx(
                  "flex min-h-9 shrink-0 cursor-pointer items-center gap-2.5 rounded-lg px-3 py-1.5 text-left text-[13px] leading-tight transition-colors duration-150 [&>svg]:size-4 [&>svg]:shrink-0",
                  active ? "bg-panel2 font-semibold text-text [&>svg]:text-accent" : "text-dim hover:bg-panel2/60 hover:text-text",
                )}
              >
                {s.icon}
                {s.label}
              </button>
            );
          })}
        </nav>
        {/* A new section starts at its top. */}
        <div key={section.id} className="min-w-0 flex-1 overflow-auto pr-2">
          <div className="flex max-w-3xl flex-col gap-6 pb-2">
            {/* The list on the left already shows which section this is. */}
            <h2 className="sr-only">{section.label}</h2>
            {section.body()}
          </div>
        </div>
      </div>
    </div>
  );
}

function General() {
  const [settings, update] = useSettings();
  const upd = useUpdate();
  const hw = useHardware();
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion().then((v) => setVersion(v ?? ""), () => {});
  }, []);
  if (!settings) return null;
  const skipped = upd.lastResult === "found" && upd.info && settings.skippedUpdate === upd.info.version;
  return (
    <>
      <Group title={t("Uygulama")}>
        <SwitchRow
          checked={settings.minimizeToTray}
          onChange={(v) => update({ minimizeToTray: v })}
          label={t("Kapatınca sistem tepsisine küçült")}
          hint={t("Pencere kapatıldığında uygulama arka planda çalışmaya ve oyunları izlemeye devam eder; arayüz bellekten çıkar, simgeye tıklayınca yeniden açılır.")}
        />
        <SwitchRow
          checked={settings.autostart ?? false}
          onChange={(v) => update({ autostart: v })}
          label={t("Windows ile başlat (tepside)")}
          hint={t("Oturum açıldığında uygulama simge durumunda sistem tepsisinde başlar.")}
        />
      </Group>

      <Group title={t("Güncellemeler")}>
        <SwitchRow
          checked={settings.checkUpdates ?? true}
          onChange={(v) => update({ checkUpdates: v })}
          label={t("Yeni sürümleri denetle")}
          hint={t("Açılışta ve 12 saatte bir GitHub'daki son sürüme bakar; yeni sürüm varsa üstte bildirir. Siz istemeden hiçbir şey indirilmez.")}
        />
        <Row
          label={version ? t("Kurulu sürüm: {version}", { version }) : t("Kurulu sürüm")}
          hint={
            upd.lastResult === "upToDate"
              ? t("Güncel sürümü kullanıyorsun.")
              : upd.lastResult === "found" && upd.info
                ? t("{version} sürümü var.", { version: upd.info.version })
                : upd.lastResult === "error"
                  ? t("Denetlenemedi: {error}", { error: tb(upd.error ?? "") })
                  : undefined
          }
        >
          {skipped && (
            <Btn small variant="ghost" onClick={() => update({ skippedUpdate: "" })}>
              {t("Atlamayı geri al")}
            </Btn>
          )}
          <Btn small onClick={checkForUpdate} disabled={upd.checking}>
            {upd.checking ? t("Denetleniyor…") : t("Şimdi denetle")}
          </Btn>
        </Row>
      </Group>

      <Group title={t("Sensör Köprüsü")}>
        <SwitchRow
          checked={settings.startBridgeOnLaunch}
          onChange={(v) => update({ startBridgeOnLaunch: v })}
          label={t("Uygulama açılışında köprüyü başlat")}
          hint={t("Gelişmiş sensörler, fan kontrolü ve FPS ölçümü açılışta hazır olur.")}
        />
        <SwitchRow
          checked={settings.bridgeElevated}
          onChange={(v) => update({ bridgeElevated: v })}
          label={t("Köprüyü yönetici olarak çalıştır")}
          hint={t("Fan kontrolü, işlemci sensörleri ve FPS ölçümü için gerekir; köprü her başladığında Windows onay ister.") + (hw?.isAdmin ? " " + t("(Uygulama zaten yönetici olarak çalışıyor.)") : "")}
        />
        <SwitchRow
          checked={settings.ecFanControl}
          onChange={(v) => update({ ecFanControl: v })}
          label={t("Deneysel dizüstü EC fan kontrolü")}
          hint={t("Gömülü denetleyiciye doğrudan yazar; risklidir. Ayrıntılar ve uyarı Sensörler & Fanlar sayfasında.")}
        />
      </Group>
    </>
  );
}

const alertLimit = (n: number) => (n <= 0 ? 0 : Math.min(110, Math.max(40, n)));

function Alerts() {
  const [settings, update] = useSettings();
  if (!settings) return null;
  return (
    <>
      <Group title={t("Sıcaklık")} note={t("Sıcaklık bu değerin üstünde kalırsa Windows bildirimi gelir. 40–110°C arası girin, 0 kapatır. Masaüstü bilgisayarlarda işlemci sıcaklığı için sensör köprüsü gerekebilir.")}>
        <NumberRow label={t("İşlemci uyarısı")} unit="°C" zeroOff value={settings.tempAlertCpuC ?? 0} min={0} max={110} fix={alertLimit} onCommit={(n) => update({ tempAlertCpuC: n })} />
        <NumberRow label={t("Ekran kartı uyarısı")} unit="°C" zeroOff value={settings.tempAlertGpuC ?? 0} min={0} max={110} fix={alertLimit} onCommit={(n) => update({ tempAlertGpuC: n })} />
      </Group>

      <Group title={t("Oyun")}>
        <SwitchRow
          checked={settings.throttleAlert ?? true}
          onChange={(v) => update({ throttleAlert: v })}
          label={t("Oyunda işlemci kısılınca bildir")}
          hint={t("Oyun sırasında işlemci 1 dakikanın en az 40 saniyesinde güç, akım ya da sıcaklık limitine takılırsa her oyun oturumunda bir kez bildirim gösterir. Sensör köprüsü gerekir.")}
        />
        <SwitchRow
          checked={settings.gameSummaryAlert ?? true}
          onChange={(v) => update({ gameSummaryAlert: v })}
          label={t("Oyun kapanınca özet göster")}
          hint={t("Süre, FPS ve en yüksek sıcaklıklar bildirim olarak gelir. Kapalıyken de Oyun Geçmişi sayfasına kaydedilir.")}
        />
      </Group>

      <Group title={t("Bilgisayar")}>
        <SwitchRow
          checked={settings.coolingAlert ?? true}
          onChange={(v) => update({ coolingAlert: v })}
          label={t("Soğutma zayıflayınca bildir")}
          hint={t("İşlemci ya da ekran kartı aynı yükte eskisinden en az 5°C daha sıcaksa ayda en çok bir kez bildirir. İlk üç hafta yalnızca veri toplar.")}
        />
        <SwitchRow
          checked={settings.hardwareAlert ?? true}
          onChange={(v) => update({ hardwareAlert: v })}
          label={t("Donanım hatası olunca bildir")}
          hint={t("Windows işlemci, bellek ya da PCIe hatası (WHEA) kaydedince bildirir. Düzeltilen hatalar için parça başına günde en çok bir kez; oyundaysanız oyundan sonra.")}
        />
        <SwitchRow
          checked={settings.newAppAlert ?? true}
          onChange={(v) => update({ newAppAlert: v })}
          label={t("Yeni bir uygulama internete çıkınca bildir")}
          hint={t("İlk üç gün bilgisayarınızdaki uygulamaları öğrenir. Windows'un kendi bileşenleri sayılmaz. Sensör köprüsü gerekir.")}
        />
      </Group>
    </>
  );
}

function BackupAndAbout() {
  const hw = useHardware();
  return (
    <>
      <BackupCard />
      <Group title={t("Hakkında")}>
        <Row
          label="PC Monitor"
          hint={
            <>
              {t("Oyun optimizasyonu, mod profil yönetimi ve canlı telemetri.")}
              {hw && (
                <span className="num block">
                  {hw.hostname}, {hw.osName} {hw.osVersion}
                </span>
              )}
            </>
          }
        />
        <Row label={t("Hata kaydı")} hint={t("Bir sorun bildirirken bu klasördeki son dosyayı ekleyin. Kayıtlar yalnızca bu bilgisayarda durur.")}>
          <Btn small onClick={() => void call(api.openLogFolder())}>
            {t("Klasörü aç")}
          </Btn>
        </Row>
      </Group>
    </>
  );
}
