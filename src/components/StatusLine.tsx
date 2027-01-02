import { AlertTriangle, CheckCircle2, Info } from "lucide-react";
import type { ReactNode } from "react";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { statusOf } from "../lib/status";
import type { Status } from "../lib/status";
import { useBridge, usePoll, useSettings, useTelemetry } from "../lib/store";
import type { CoolingHealth, DiskHealth, SystemHealth } from "../lib/types";
import { StartBridge } from "./BridgeStatus";
import { useGuard } from "./GuardBanner";
import { Btn, cx } from "./ui";

export type StatusPage = "hardware" | "sensors" | "processes";

const LOOK: Record<Status["tone"], { icon: typeof Info; icons: string; box: string }> = {
  ok: { icon: CheckCircle2, icons: "text-ok", box: "border-line bg-panel" },
  info: { icon: Info, icons: "text-accent2", box: "border-line bg-panel" },
  warn: { icon: AlertTriangle, icons: "text-warn", box: "border-warn/35 bg-warn/8" },
  hot: { icon: AlertTriangle, icons: "text-hot", box: "border-hot/40 bg-hot/10" },
};

const deg = (v: number | undefined) => (v ?? 0).toFixed(0);

function words(s: Status): { title: string; text: string; page?: StatusPage } {
  switch (s.id) {
    case "ok":
      return { title: t("Her şey yolunda."), text: t("Sıcaklıklar, bellek ve diskler iyi durumda; ciddi bir donanım hatası yok.") };
    case "reading":
      return { title: t("Bilgisayara bakılıyor…"), text: "" };
    case "blind":
      return { title: t("Görünen bir sorun yok."), text: t("İşlemci sıcaklığı ve fanlar için sensör köprüsünün yönetici olarak çalışması gerekir.") };
    case "noTemp":
      return { title: t("Görünen bir sorun yok."), text: t("Sensör köprüsü çalışıyor ama işlemci sıcaklığını okuyamıyor."), page: "sensors" };
    case "guard":
      return { title: t("Soğutmada sorun var."), text: t("Ne olduğu en üstteki uyarıda yazıyor."), page: "sensors" };
    case "cpuHot":
      return { title: t("İşlemci çok sıcak: {n}°C.", { n: deg(s.value) }), text: t("Turbo soğutma fanları 2 dakika hızlandırır. Sık oluyorsa fanlara ve toza bakın."), page: "sensors" };
    case "gpuHot":
      return { title: t("Ekran kartı çok sıcak: {n}°C.", { n: deg(s.value) }), text: t("Turbo soğutma fanları 2 dakika hızlandırır. Sık oluyorsa fanlara ve toza bakın."), page: "sensors" };
    case "throttle":
      return { title: t("İşlemci sıcaktan yavaşlıyor."), text: t("Daha hızlı bir fan profili performansı geri getirebilir."), page: "sensors" };
    case "disk":
      return s.tone === "hot"
        ? { title: t("{name} arızalanıyor olabilir.", { name: s.name }), text: t("Önemli dosyalarınızı hemen yedekleyin."), page: "hardware" }
        : { title: t("{name} yıpranmış.", { name: s.name }), text: t("Çalışıyor, ama önemli dosyalarınızın yedeği olsun."), page: "hardware" };
    case "hardware":
      return { title: t("Son bir haftada ciddi bir donanım hatası oldu."), text: t("Hız aşırtma ya da bellek ayarı yaptıysanız önce onu geri alın."), page: "hardware" };
    case "memory":
      return { title: t("Bellek dolmak üzere."), text: t("Kullanmadığınız programları kapatmak yer açar."), page: "processes" };
    case "vram":
      return { title: t("Ekran belleği doldu."), text: t("Oyun takılıyorsa doku kalitesini bir kademe düşürün.") };
    case "cooling":
      return {
        title: s.name === "gpu" ? t("Ekran kartı eskisinden {n}°C daha sıcak çalışıyor.", { n: deg(s.value) }) : t("İşlemci eskisinden {n}°C daha sıcak çalışıyor.", { n: deg(s.value) }),
        text: t("Aynı yükte ölçüldü. Çoğu zaman nedeni tozdur."),
        page: "hardware",
      };
  }
}

const PAGE: Record<StatusPage, string> = { hardware: t("Donanım"), sensors: t("Sensörler & Fanlar"), processes: t("İşlemler") };

/** One sentence that answers "is my computer all right?". */
export function StatusLine({ className, onOpen }: { className?: string; onOpen: (page: StatusPage) => void }) {
  const samples = useTelemetry();
  const bridge = useBridge();
  const [settings] = useSettings();
  const [guard] = useGuard();
  const disks = usePoll<DiskHealth[]>(() => api.getDiskHealth(), 600_000);
  const health = usePoll<SystemHealth>(() => api.getHealth(), 600_000);
  const cooling = usePoll<CoolingHealth[]>(() => api.getCooling(), 600_000);
  const status = statusOf({
    samples,
    cpuLimit: settings?.tempAlertCpuC ?? 0,
    gpuLimit: settings?.tempAlertGpuC ?? 0,
    bridge,
    guard: guard.stopped.length > 0 || guard.boosting != null || guard.shuttingDown,
    disks: disks.data,
    errors: health.data?.errors ?? null,
    cooling: cooling.data,
    now: Date.now(),
  });
  const { title, text, page } = words(status);
  const look = LOOK[status.tone];
  let action: ReactNode = null;
  if (status.id === "blind") action = <StartBridge />;
  else if (page)
    action = (
      <Btn small onClick={() => onOpen(page)}>
        {t("{page} sayfasını aç", { page: PAGE[page] })}
      </Btn>
    );
  return (
    <section role="status" className={cx("flex min-h-13 items-center gap-3 rounded-xl border px-4 py-2 shadow-card", look.box, className)}>
      <look.icon className={cx("size-5 shrink-0", look.icons)} />
      <p className="min-w-0 flex-1 text-[13px] leading-snug text-dim">
        <span className="text-[15px] font-semibold text-text">{title}</span> {text}
      </p>
      {action}
    </section>
  );
}
