import { useEffect, useState } from "react";
import { Keyboard, Settings as SettingsIcon, ShieldCheck, Thermometer } from "lucide-react";
import { checkForUpdate, useHardware, useSettings, useUpdate } from "../lib/store";
import { Btn, Card, Empty, Field, Input, PageHeader, Toggle } from "../components/ui";

function comboFromEvent(e: React.KeyboardEvent): string | null {
  const k = e.key;
  if (["Control", "Shift", "Alt", "Meta"].includes(k)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  let key = k.length === 1 ? k.toUpperCase() : k;
  if (key === " ") key = "Space";
  // function keys may stand alone; other keys need at least one modifier
  if (!parts.length && !/^F\d{1,2}$/.test(key)) return null;
  parts.push(key);
  return parts.join("+");
}

export default function SettingsPage() {
  const [settings, update] = useSettings();
  const upd = useUpdate();
  const hw = useHardware();
  const [hotkey, setHotkey] = useState("");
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
      setHotkey(settings.benchmarkHotkey);
      setSecs(String(settings.benchmarkSeconds));
    }
  }, [settings?.benchmarkHotkey, settings?.benchmarkSeconds]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!settings)
    return (
      <div className="flex h-full flex-col">
        <PageHeader title="Ayarlar" />
        <Empty>Ayarlar yüklenemedi (arka uç çalışmıyor olabilir).</Empty>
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
      <PageHeader title="Ayarlar" sub="Değişiklikler anında kaydedilir" />
      <div className="grid min-h-0 flex-1 grid-cols-12 content-start gap-4 overflow-auto pr-1">
        <Card title="Genel" icon={<SettingsIcon />} className="col-span-12 lg:col-span-6">
          <Toggle
            checked={settings.minimizeToTray}
            onChange={(v) => update({ minimizeToTray: v })}
            label="Kapatınca sistem tepsisine küçült"
            hint="Pencere kapatıldığında uygulama arka planda çalışmaya ve oyunları izlemeye devam eder."
          />
          <Toggle
            checked={settings.autostart ?? false}
            onChange={(v) => update({ autostart: v })}
            label="Windows ile başlat (tepside)"
            hint="Oturum açıldığında uygulama simge durumunda sistem tepsisinde başlar."
          />
          <Toggle
            checked={settings.checkUpdates ?? true}
            onChange={(v) => update({ checkUpdates: v })}
            label="Yeni sürümleri denetle"
            hint="Açılışta ve 12 saatte bir GitHub'daki son sürüme bakar; yeni sürüm varsa üstte bildirir. Hiçbir şey kendiliğinden indirilmez."
          />
          <div className="flex items-center gap-3 text-xs text-dim">
            <Btn small onClick={() => void checkForUpdate()} disabled={upd.checking}>
              {upd.checking ? "Denetleniyor…" : "Şimdi denetle"}
            </Btn>
            <span>
              {upd.lastResult === "upToDate" && "Güncel sürümü kullanıyorsun."}
              {upd.lastResult === "found" && upd.info && `${upd.info.version} sürümü var.`}
              {upd.lastResult === "error" && `Denetlenemedi: ${upd.error ?? ""}`}
            </span>
            {upd.lastResult === "found" && upd.info && settings.skippedUpdate === upd.info.version && (
              <Btn small variant="ghost" onClick={() => update({ skippedUpdate: "" })}>
                Atlamayı geri al
              </Btn>
            )}
          </div>
          <Toggle
            checked={settings.autoOptimize}
            onChange={(v) => update({ autoOptimize: v })}
            label="Otomatik oyun modu"
            hint="Ayrıntılı ayarlar Oyunlar sayfasındadır."
          />
        </Card>

        <Card title="Sensör Köprüsü" icon={<ShieldCheck />} className="col-span-12 lg:col-span-6">
          <Toggle
            checked={settings.startBridgeOnLaunch}
            onChange={(v) => update({ startBridgeOnLaunch: v })}
            label="Uygulama açılışında köprüyü başlat"
            hint="Gelişmiş sensörler, fan kontrolü ve FPS ölçümü açılışta hazır olur."
          />
          <Toggle
            checked={settings.bridgeElevated}
            onChange={(v) => update({ bridgeElevated: v })}
            label="Köprüyü yönetici olarak çalıştır"
            hint={`Donanım portları ve ETW için gerekir; her başlatmada UAC onayı sorulur.${hw?.isAdmin ? " (Uygulama zaten yönetici olarak çalışıyor.)" : ""}`}
          />
          <Toggle
            checked={settings.ecFanControl}
            onChange={(v) => update({ ecFanControl: v })}
            label="Deneysel dizüstü EC fan kontrolü"
            hint="Gömülü denetleyiciye doğrudan yazar; risklidir. Ayrıntılar ve uyarı Sensörler & Fanlar sayfasında."
          />
        </Card>

        <Card title="Uyarılar" icon={<Thermometer />} className="col-span-12 lg:col-span-6">
          <Field label="CPU sıcaklık uyarısı (°C, 0 = kapalı)" hint="Sıcaklık bu değerin üstünde kalırsa Windows bildirimi gösterilir. Masaüstü bilgisayarlarda CPU sıcaklığı için gelişmiş sensörler gerekebilir.">
            <Input type="number" min={0} max={110} className="num w-24 text-right" value={cpuAlert} onChange={(e) => setCpuAlert(e.target.value)} onBlur={() => commitAlert("tempAlertCpuC", cpuAlert, setCpuAlert)} onKeyDown={(e) => e.key === "Enter" && commitAlert("tempAlertCpuC", cpuAlert, setCpuAlert)} />
          </Field>
          <Field label="GPU sıcaklık uyarısı (°C, 0 = kapalı)" hint="40–110 arası bir eşik girin.">
            <Input type="number" min={0} max={110} className="num w-24 text-right" value={gpuAlert} onChange={(e) => setGpuAlert(e.target.value)} onBlur={() => commitAlert("tempAlertGpuC", gpuAlert, setGpuAlert)} onKeyDown={(e) => e.key === "Enter" && commitAlert("tempAlertGpuC", gpuAlert, setGpuAlert)} />
          </Field>
          <Toggle
            checked={settings.throttleAlert ?? true}
            onChange={(v) => update({ throttleAlert: v })}
            label="Oyunda işlemci kısılınca bildir"
            hint="Oyun sırasında işlemci 1 dakikanın en az 40 saniyesinde güç, akım ya da sıcaklık limitine takılırsa her oyun oturumunda bir kez bildirim gösterir. Sensör köprüsü gerekir."
          />
        </Card>

        <Card title="Benchmark" icon={<Keyboard />} className="col-span-12 lg:col-span-6">
          <Field label="Kısayol tuşu" hint="Kutuya tıklayıp tuş kombinasyonuna basın (ör. Ctrl+Alt+B)">
            <div className="flex gap-1.5">
              <Input
                className="num w-36 text-center"
                value={hotkey}
                readOnly
                placeholder="Tuşa basın…"
                onKeyDown={(e) => {
                  e.preventDefault();
                  const c = comboFromEvent(e);
                  if (c) {
                    setHotkey(c);
                    update({ benchmarkHotkey: c });
                  }
                }}
              />
              <Btn
                onClick={() => {
                  setHotkey("");
                  update({ benchmarkHotkey: "" });
                }}
              >
                Kaldır
              </Btn>
            </div>
          </Field>
          <Field label="Varsayılan süre" hint="Kısayol ile başlatılan kaydın süresi (saniye)">
            <Input type="number" min={5} max={600} className="num w-24 text-right" value={secs} onChange={(e) => setSecs(e.target.value)} onBlur={commitSecs} onKeyDown={(e) => e.key === "Enter" && commitSecs()} />
          </Field>
        </Card>

        <Card title="Hakkında" className="col-span-12 lg:col-span-6">
          <div className="text-[13px] leading-relaxed text-dim">
            PC Monitor — oyun optimizasyonu, mod profil yönetimi ve canlı telemetri.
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
        </Card>
      </div>
    </div>
  );
}
