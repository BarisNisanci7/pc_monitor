import { useEffect, useState } from "react";
import { Keyboard, Settings as SettingsIcon, ShieldCheck, Thermometer } from "lucide-react";
import { t, tb } from "../lib/i18n";
import { api } from "../lib/api";
import { call, checkForUpdate, useHardware, useSettings, useUpdate } from "../lib/store";
import { Btn, Card, Empty, Field, Input, PageHeader, Select, Toggle } from "../components/ui";
import { PowerSourceCard } from "../components/PowerSourceCard";
import { CoolingGuardCard } from "../components/CoolingGuardCard";
import { HotkeyInput } from "../components/HotkeyInput";
import { ShortcutsCard } from "../components/ShortcutsCard";
import { KeysCard } from "../components/KeysCard";
import { BackupCard } from "../components/BackupCard";

export default function SettingsPage() {
  const [settings, update] = useSettings();
  const upd = useUpdate();
  const hw = useHardware();
  const [secs, setSecs] = useState("30");
  const [cpuAlert, setCpuAlert] = useState("0");
  const [gpuAlert, setGpuAlert] = useState("0");

  useEffect(() => {
    if (settings) {
      setCpuAlert(String(settings.tempAlertCpuC ?? 0));
      setGpuAlert(String(settings.tempAlertGpuC ?? 0));
    }
  }, [settings?.tempAlertCpuC, settings?.tempAlertGpuC]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (settings) {
      setSecs(String(settings.benchmarkSeconds));
    }
  }, [settings?.benchmarkSeconds]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!settings)
    return (
      <div className="flex h-full flex-col">
        <PageHeader title={t("Ayarlar")} />
        <Empty>{t("Ayarlar yüklenemedi (arka uç çalışmıyor olabilir).")}</Empty>
      </div>
    );

  const commitSecs = () => {
    const n = Math.min(600, Math.max(5, Math.round(Number(secs) || 30)));
    setSecs(String(n));
    if (n !== settings.benchmarkSeconds) update({ benchmarkSeconds: n });
  };

  const commitAlert = (key: "tempAlertCpuC" | "tempAlertGpuC", raw: string, set: (v: string) => void) => {
    const n0 = Math.round(Number(raw) || 0);
    const n = n0 <= 0 ? 0 : Math.min(110, Math.max(40, n0));
    set(String(n));
    if (n !== settings[key]) update({ [key]: n });
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader title={t("Ayarlar")} sub={t("Değişiklikler anında kaydedilir")} />
      <div className="grid min-h-0 flex-1 auto-rows-max grid-cols-12 content-start gap-4 overflow-auto pr-1">
        <Card title={t("Genel")} icon={<SettingsIcon />} className="col-span-12 lg:col-span-6">
          <Toggle
            checked={settings.minimizeToTray}
            onChange={(v) => update({ minimizeToTray: v })}
            label={t("Kapatınca sistem tepsisine küçült")}
            hint={t("Pencere kapatıldığında uygulama arka planda çalışmaya ve oyunları izlemeye devam eder; arayüz bellekten çıkar, simgeye tıklayınca yeniden açılır.")}
          />
          <Toggle
            checked={settings.autostart ?? false}
            onChange={(v) => update({ autostart: v })}
            label={t("Windows ile başlat (tepside)")}
            hint={t("Oturum açıldığında uygulama simge durumunda sistem tepsisinde başlar.")}
          />
          <Toggle
            checked={settings.checkUpdates ?? true}
            onChange={(v) => update({ checkUpdates: v })}
            label={t("Yeni sürümleri denetle")}
            hint={t("Açılışta ve 12 saatte bir GitHub'daki son sürüme bakar; yeni sürüm varsa üstte bildirir. Siz istemeden hiçbir şey indirilmez.")}
          />
          <div className="flex items-center gap-3 text-xs text-dim">
            <Btn small onClick={checkForUpdate} disabled={upd.checking}>
              {upd.checking ? t("Denetleniyor…") : t("Şimdi denetle")}
            </Btn>
            <span>
              {upd.lastResult === "upToDate" && t("Güncel sürümü kullanıyorsun.")}
              {upd.lastResult === "found" && upd.info && t("{version} sürümü var.", { version: upd.info.version })}
              {upd.lastResult === "error" && t("Denetlenemedi: {error}", { error: tb(upd.error ?? "") })}
            </span>
            {upd.lastResult === "found" && upd.info && settings.skippedUpdate === upd.info.version && (
              <Btn small variant="ghost" onClick={() => update({ skippedUpdate: "" })}>
                {t("Atlamayı geri al")}
              </Btn>
            )}
          </div>
          <Toggle
            checked={settings.autoOptimize}
            onChange={(v) => update({ autoOptimize: v })}
            label={t("Otomatik oyun modu")}
            hint={t("Ayrıntılı ayarlar Oyunlar sayfasındadır.")}
          />
        </Card>

        <Card title={t("Sensör Köprüsü")} icon={<ShieldCheck />} className="col-span-12 lg:col-span-6">
          <Toggle
            checked={settings.startBridgeOnLaunch}
            onChange={(v) => update({ startBridgeOnLaunch: v })}
            label={t("Uygulama açılışında köprüyü başlat")}
            hint={t("Gelişmiş sensörler, fan kontrolü ve FPS ölçümü açılışta hazır olur.")}
          />
          <Toggle
            checked={settings.bridgeElevated}
            onChange={(v) => update({ bridgeElevated: v })}
            label={t("Köprüyü yönetici olarak çalıştır")}
            hint={t("Donanım portları ve ETW için gerekir; her başlatmada UAC onayı sorulur.") + (hw?.isAdmin ? " " + t("(Uygulama zaten yönetici olarak çalışıyor.)") : "")}
          />
          <Toggle
            checked={settings.ecFanControl}
            onChange={(v) => update({ ecFanControl: v })}
            label={t("Deneysel dizüstü EC fan kontrolü")}
            hint={t("Gömülü denetleyiciye doğrudan yazar; risklidir. Ayrıntılar ve uyarı Sensörler & Fanlar sayfasında.")}
          />
        </Card>

        <PowerSourceCard />

        <KeysCard />

        <Card title={t("Uyarılar")} icon={<Thermometer />} className="col-span-12 lg:col-span-6">
          <Field label={t("CPU sıcaklık uyarısı (°C, 0 = kapalı)")} hint={t("Sıcaklık bu değerin üstünde kalırsa Windows bildirimi gösterilir. Masaüstü bilgisayarlarda CPU sıcaklığı için gelişmiş sensörler gerekebilir.")}>
            <Input type="number" min={0} max={110} className="num w-24 text-right" value={cpuAlert} onChange={(e) => setCpuAlert(e.target.value)} onBlur={() => commitAlert("tempAlertCpuC", cpuAlert, setCpuAlert)} onKeyDown={(e) => e.key === "Enter" && commitAlert("tempAlertCpuC", cpuAlert, setCpuAlert)} />
          </Field>
          <Field label={t("GPU sıcaklık uyarısı (°C, 0 = kapalı)")} hint={t("40–110 arası bir eşik girin.")}>
            <Input type="number" min={0} max={110} className="num w-24 text-right" value={gpuAlert} onChange={(e) => setGpuAlert(e.target.value)} onBlur={() => commitAlert("tempAlertGpuC", gpuAlert, setGpuAlert)} onKeyDown={(e) => e.key === "Enter" && commitAlert("tempAlertGpuC", gpuAlert, setGpuAlert)} />
          </Field>
          <Toggle
            checked={settings.throttleAlert ?? true}
            onChange={(v) => update({ throttleAlert: v })}
            label={t("Oyunda işlemci kısılınca bildir")}
            hint={t("Oyun sırasında işlemci 1 dakikanın en az 40 saniyesinde güç, akım ya da sıcaklık limitine takılırsa her oyun oturumunda bir kez bildirim gösterir. Sensör köprüsü gerekir.")}
          />
          <Toggle
            checked={settings.gameSummaryAlert ?? true}
            onChange={(v) => update({ gameSummaryAlert: v })}
            label={t("Oyun kapanınca özet göster")}
            hint={t("Süre, FPS ve en yüksek sıcaklıklar bildirim olarak gelir. Kapalıyken de Oyun Geçmişi sayfasına kaydedilir.")}
          />
          <Toggle
            checked={settings.coolingAlert ?? true}
            onChange={(v) => update({ coolingAlert: v })}
            label={t("Soğutma zayıflayınca bildir")}
            hint={t("İşlemci ya da ekran kartı aynı yükte eskisinden en az 5°C daha sıcaksa ayda en çok bir kez bildirir. İlk üç hafta yalnızca veri toplar.")}
          />
          <Toggle
            checked={settings.hardwareAlert ?? true}
            onChange={(v) => update({ hardwareAlert: v })}
            label={t("Donanım hatası olunca bildir")}
            hint={t("Windows işlemci, bellek ya da PCIe hatası (WHEA) kaydedince bildirir. Düzeltilen hatalar için parça başına günde en çok bir kez; oyundaysanız oyundan sonra.")}
          />
          <Toggle
            checked={settings.newAppAlert ?? true}
            onChange={(v) => update({ newAppAlert: v })}
            label={t("Yeni bir uygulama internete çıkınca bildir")}
            hint={t("İlk üç gün bilgisayarınızdaki uygulamaları öğrenir. Windows'un kendi bileşenleri sayılmaz. Sensör köprüsü gerekir.")}
          />
        </Card>

        <CoolingGuardCard />

        <ShortcutsCard />

        <Card title={t("Benchmark")} icon={<Keyboard />} className="col-span-12 lg:col-span-6">
          <Field label={t("Kısayol tuşu")} hint={t("Kutuya tıklayıp tuş kombinasyonuna basın (ör. Ctrl+Alt+B)")}>
            <HotkeyInput label={t("Kısayol tuşu")} value={settings.benchmarkHotkey} onChange={(v) => update({ benchmarkHotkey: v })} />
          </Field>
          <Field label={t("Varsayılan süre")} hint={t("Kısayol ile başlatılan kaydın süresi (saniye)")}>
            <Input type="number" min={5} max={600} className="num w-24 text-right" value={secs} onChange={(e) => setSecs(e.target.value)} onBlur={commitSecs} onKeyDown={(e) => e.key === "Enter" && commitSecs()} />
          </Field>
        </Card>

        <BackupCard />

        <Card title={t("Hakkında")} className="col-span-12 lg:col-span-6">
          <div className="text-[13px] leading-relaxed text-dim">
            {t("PC Monitor — oyun optimizasyonu, mod profil yönetimi ve canlı telemetri.")}
            <br />
            Tauri v2 · Rust · React
            {hw && (
              <>
                <br />
                <span className="num text-faint">
                  {hw.hostname} · {hw.osName} {hw.osVersion}
                </span>
              </>
            )}
          </div>
          <div className="mt-3 flex items-center gap-3">
            <Btn small onClick={() => void call(api.openLogFolder())}>
              {t("Hata kaydını aç")}
            </Btn>
            <span className="text-xs leading-snug text-dim">{t("Bir sorun bildirirken bu klasördeki son dosyayı ekleyin. Kayıtlar yalnızca bu bilgisayarda durur.")}</span>
          </div>
        </Card>
      </div>
    </div>
  );
}
