import { useState } from "react";
import type { ReactNode } from "react";
import { Fan, Gamepad2, Gauge, Power, ShieldCheck } from "lucide-react";
import { api } from "../lib/api";
import { getLang, t } from "../lib/i18n";
import type { Lang } from "../lib/i18n";
import { setBridgeApproval, startBridge, useBridge, useBridgeApproval, useHardware, usePoll, useSettings } from "../lib/store";
import type { PowerPlan } from "../lib/types";
import { Btn, Segmented, Switch } from "./ui";

function Choice({ icon, label, hint, checked, onChange }: { icon: ReactNode; label: string; hint: ReactNode; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="flex cursor-pointer items-start gap-4 px-5 py-4">
      <span className="mt-0.5 shrink-0 text-accent [&>svg]:size-5">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="block text-sm font-semibold">{label}</span>
        <span className="mt-1 block text-[13px] leading-relaxed text-dim">{hint}</span>
      </span>
      <Switch checked={checked} onChange={onChange} className="mt-0.5" />
    </label>
  );
}

/** The first start: what needs a yes before the app may do it. Shown until it is answered. */
export function Welcome() {
  const [settings, update] = useSettings();
  const bridge = useBridge();
  const hw = useHardware();
  const plans = usePoll<PowerPlan[]>(() => api.listPowerPlans(), null);
  const approval = useBridgeApproval();
  const [sensors, setSensors] = useState(true);
  const [once, setOnce] = useState(false);
  const [gameMode, setGameMode] = useState(true);
  const [autostart, setAutostart] = useState(false);
  if (!settings || settings.welcomed) return null;

  const canStart = bridge?.status !== "missing";
  const plan = plans.data?.find((p) => p.guid === settings.powerPlanOnGame);
  const changes = [
    plan ? t("Oyun sırasında Windows güç planını “{name}” yapar.", { name: plan.name }) : t("Bir oyun açılınca devreye girer."),
    t("İşlemciyi önce oyuna verir, tarayıcıları geri plana alır."),
    settings.pinGameToPreferred && hw?.cpu.gameMask && t("Oyunu işlemcinin oyuna en uygun çekirdeklerinde çalıştırır."),
    t("Oyun kapanınca hepsi eski haline döner."),
  ].filter(Boolean);

  const start = async () => {
    update({ welcomed: true, startBridgeOnLaunch: sensors && canStart, autoOptimize: gameMode, autostart });
    if (!sensors || !canStart || bridge?.status === "running") return;
    // Without the approval the bridge starts all the same: Windows then asks for that.
    if (once && approval === "off") await setBridgeApproval(true);
    startBridge();
  };

  return (
    <div className="fade-in fixed inset-0 z-40 flex items-center justify-center bg-bg/80 p-6 backdrop-blur-sm">
      <div role="dialog" aria-modal="true" aria-labelledby="welcome-title" className="pop-in flex max-h-full w-full max-w-xl flex-col overflow-hidden rounded-2xl border border-line2 bg-panel shadow-pop">
        <header className="flex shrink-0 items-start gap-4 px-5 pb-5 pt-5">
          <span className="flex size-11 shrink-0 items-center justify-center rounded-xl bg-linear-to-br from-accent to-accent2 text-bg">
            <Gauge className="size-6" strokeWidth={2.4} />
          </span>
          <div className="min-w-0 flex-1">
            <h2 id="welcome-title" className="text-xl font-semibold leading-tight tracking-tight">
              {t("PC Monitor'e hoş geldiniz")}
            </h2>
            <p className="mt-1 text-[13px] leading-relaxed text-dim">{t("Başlamadan birkaç seçim. Hepsini sonra değiştirebilirsiniz.")}</p>
          </div>
          <Segmented<Lang>
            value={getLang()}
            onChange={(language) => language !== getLang() && update({ language })}
            options={[
              { value: "en", label: "English" },
              { value: "tr", label: "Türkçe" },
            ]}
          />
        </header>
        <div className="min-h-0 divide-y divide-line overflow-auto border-y border-line">
          <Choice
            icon={<Fan />}
            label={t("Sıcaklık, fan ve FPS")}
            hint={t("İşlemci sıcaklığını okumak, fanları yönetmek ve oyunlarda FPS ölçmek için küçük bir yardımcı program, sensör köprüsü, yönetici olarak çalışır ve uygulamayla birlikte başlar. Kapalıyken yalnızca kullanım oranları ve ekran kartı görünür.")}
            checked={sensors}
            onChange={setSensors}
          />
          {sensors && canStart && approval === "off" && (
            <Choice
              icon={<ShieldCheck />}
              label={t("Windows onayını bir kez sor")}
              hint={t("Seçmezseniz Windows, köprü her başladığında sorar. Seçerseniz başka programlar da köprüyü sormadan başlatabilir ve fanları, ışıkları, programların internet erişimini değiştirebilir.")}
              checked={once}
              onChange={setOnce}
            />
          )}
          <Choice icon={<Gamepad2 />} label={t("Otomatik oyun modu")} hint={changes.join(" ")} checked={gameMode} onChange={setGameMode} />
          <Choice icon={<Power />} label={t("Windows ile başlat")} hint={t("Oturum açınca pencere göstermeden saatin yanında çalışmaya başlar.")} checked={autostart} onChange={setAutostart} />
        </div>
        <footer className="flex shrink-0 items-center gap-4 px-5 py-4">
          <p className="min-w-0 flex-1 text-xs leading-snug text-dim">{sensors && canStart && approval !== "on" && !hw?.isAdmin ? t("Başla'ya basınca Windows'un onay penceresi açılır.") : null}</p>
          <Btn variant="primary" className="h-10 px-6" autoFocus onClick={() => void start()}>
            {t("Başla")}
          </Btn>
        </footer>
      </div>
    </div>
  );
}
