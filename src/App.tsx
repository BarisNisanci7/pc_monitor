import { Fragment, useEffect, useState } from "react";
import type { ReactNode } from "react";
import { Activity, Cpu, Fan, Gamepad2, Gauge, History, Layers, LayoutDashboard, Lightbulb, ListTree, MonitorPlay, Network as NetworkIcon, Settings as SettingsIcon, Timer } from "lucide-react";
import { initTelemetry, useLatest, useSettings } from "./lib/store";
import { getLang, setLang, t } from "./lib/i18n";
import type { Lang } from "./lib/i18n";
import { GPU_LOAD, fmt, fmtUnit, tempColor } from "./lib/format";
import { TelemetryPanel } from "./components/TelemetryPanel";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { BridgeRow } from "./components/BridgeStatus";
import { BrightnessTrouble } from "./components/BrightnessCard";
import { GuardBanner } from "./components/GuardBanner";
import { TurboBanner } from "./components/TurboBanner";
import { LoadProblemBanner } from "./components/LoadProblemBanner";
import { OsdBlockedBanner } from "./components/OsdBlockedBanner";
import { RivalsBanner } from "./components/RivalsBanner";
import { UpdateBanner } from "./components/UpdateBanner";
import { Welcome } from "./components/Welcome";
import { OverlayWindow } from "./components/OverlayWindow";
import { Toasts, cx } from "./components/ui";
import { Bar } from "./components/charts";
import Dashboard from "./pages/Dashboard";
import Hardware from "./pages/Hardware";
import Sensors from "./pages/Sensors";
import Games from "./pages/Games";
import Processes from "./pages/Processes";
import Profiles from "./pages/Profiles";
import Telemetry from "./pages/Telemetry";
import Lighting from "./pages/Lighting";
import Network from "./pages/Network";
import Benchmark from "./pages/Benchmark";
import Sessions from "./pages/Sessions";
import OsdPage from "./pages/OsdPage";
import SettingsPage from "./pages/SettingsPage";

type PageId = "dashboard" | "hardware" | "sensors" | "network" | "games" | "sessions" | "processes" | "profiles" | "telemetry" | "lighting" | "benchmark" | "osd" | "settings";

const NAV: { id: PageId; label: string; icon: ReactNode; group: string }[] = [
  { id: "dashboard", label: t("Genel Bakış"), icon: <LayoutDashboard />, group: t("İzleme") },
  { id: "hardware", label: t("Donanım"), icon: <Cpu />, group: t("İzleme") },
  { id: "sensors", label: t("Sensörler & Fanlar"), icon: <Fan />, group: t("İzleme") },
  { id: "telemetry", label: t("Telemetri"), icon: <Activity />, group: t("İzleme") },
  { id: "network", label: t("Ağ"), icon: <NetworkIcon />, group: t("İzleme") },
  { id: "lighting", label: t("Aydınlatma"), icon: <Lightbulb />, group: t("İzleme") },
  { id: "games", label: t("Oyunlar"), icon: <Gamepad2 />, group: t("Oyun") },
  { id: "sessions", label: t("Oyun Geçmişi"), icon: <History />, group: t("Oyun") },
  { id: "processes", label: t("İşlemler"), icon: <ListTree />, group: t("Oyun") },
  { id: "profiles", label: t("Mod Profilleri"), icon: <Layers />, group: t("Oyun") },
  { id: "benchmark", label: t("Benchmark"), icon: <Timer />, group: t("Oyun") },
  { id: "osd", label: t("Oyun İçi Gösterge"), icon: <MonitorPlay />, group: t("Oyun") },
  { id: "settings", label: t("Ayarlar"), icon: <SettingsIcon />, group: t("Sistem") },
];

function loadPage(): PageId {
  try {
    const p = localStorage.getItem("pcm.page") as PageId | null;
    if (p && NAV.some((n) => n.id === p)) return p;
  } catch {
    /* ignore */
  }
  return "dashboard";
}

function StatusRow({ label, usage, temp, color }: { label: string; usage: number | null | undefined; temp: number | null | undefined; color?: string }) {
  return (
    <div>
      <div className="mb-1 flex items-baseline gap-2 text-xs">
        <span className="font-medium text-dim">{label}</span>
        <span className="num ml-auto text-text">{fmtUnit(usage ?? null, 0, "%")}</span>
        <span className="num w-8 text-right" style={{ color: tempColor(temp) }}>
          {fmt(temp, 0, "°")}
        </span>
      </div>
      <Bar value={usage} color={color} className="h-1.5" />
    </div>
  );
}

function SidebarStatus({ onBridge }: { onBridge: () => void }) {
  const s = useLatest();
  return (
    <div className="m-3 flex flex-col gap-3 rounded-xl border border-line bg-bg/50 p-3">
      <StatusRow label="CPU" usage={s?.cpu.usage} temp={s?.cpu.tempC} />
      <StatusRow label="GPU" usage={s?.gpu?.usage} temp={s?.gpu?.tempC} color={GPU_LOAD} />
      {s?.game && (
        <div className="flex items-center gap-2 border-t border-line pt-2.5 text-xs text-accent">
          <span className="pulse size-2 shrink-0 rounded-full bg-accent" />
          <span className="truncate font-medium">{s.game.name}</span>
          {s.fps && <span className="num ml-auto shrink-0">{s.fps.fps.toFixed(0)} FPS</span>}
        </div>
      )}
      <BridgeRow onOpen={onBridge} />
    </div>
  );
}

const LANGS: { id: Lang; short: string; name: string }[] = [
  { id: "en", short: "EN", name: "English" },
  { id: "tr", short: "TR", name: "Türkçe" },
];

/** Always in view, and named in its own language so it can be found from either one. */
function LanguageSwitch() {
  const [settings, update] = useSettings();
  return (
    <div role="group" aria-label="Language / Dil" className="ml-auto flex shrink-0 rounded-md border border-line bg-bg/60 p-0.5">
      {LANGS.map((l) => {
        const active = getLang() === l.id;
        return (
          <button
            key={l.id}
            type="button"
            title={l.name}
            aria-label={l.name}
            aria-pressed={active}
            disabled={!settings}
            onClick={() => !active && update({ language: l.id })}
            className={cx(
              "h-5 cursor-pointer rounded px-1.5 text-[10px] font-semibold transition-colors duration-150",
              active ? "bg-accent/15 text-accent" : "text-faint hover:bg-panel2 hover:text-text",
            )}
          >
            {l.short}
          </button>
        );
      })}
    </div>
  );
}

function MainApp() {
  const [page, setPage] = useState<PageId>(loadPage);
  const go = (p: PageId) => {
    setPage(p);
    try {
      localStorage.setItem("pcm.page", p);
    } catch {
      /* ignore */
    }
  };
  const groups = [...new Set(NAV.map((n) => n.group))];

  return (
    <div className="app-bg flex h-full">
      <aside className="flex w-60 shrink-0 flex-col border-r border-line bg-panel/80">
        <div className="flex h-16 shrink-0 items-center gap-2.5 px-4">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-linear-to-br from-accent to-accent2 text-bg shadow-[0_6px_18px_-6px_var(--color-accent)]">
            <Gauge className="size-5" strokeWidth={2.4} />
          </span>
          <div className="min-w-0 leading-tight">
            <div className="text-[15px] font-semibold tracking-tight" style={{ fontFamily: "var(--font-display)" }}>
              PC Monitor
            </div>
            <div className="truncate text-[11px] text-faint">{t("Performans merkezi")}</div>
          </div>
          <LanguageSwitch />
        </div>
        {/* One flat column: in a short window the rows and the gaps between groups give way before the menu scrolls. */}
        <nav className="flex min-h-0 flex-1 flex-col overflow-auto px-3 pb-1.5">
          {groups.map((g, i) => (
            <Fragment key={g}>
              {i > 0 && <div className="h-2.5" />}
              <div className="shrink-0 px-3 pb-1.5 pt-2 text-[11px] font-semibold uppercase tracking-wider text-faint">{g}</div>
              {NAV.filter((n) => n.group === g).map((n) => {
                const active = page === n.id;
                return (
                  <button
                    key={n.id}
                    type="button"
                    onClick={() => go(n.id)}
                    aria-current={active ? "page" : undefined}
                    className={cx(
                      "relative mb-0.5 flex h-9 min-h-7 w-full cursor-pointer items-center gap-3 rounded-lg px-3 text-left text-[13px] transition-colors duration-150 [&>svg]:size-4 [&>svg]:shrink-0",
                      active ? "bg-accent/12 font-semibold text-accent" : "text-dim hover:bg-panel2 hover:text-text",
                    )}
                  >
                    {active && <span className="absolute inset-y-2 -left-3 w-1 rounded-r-full bg-accent" />}
                    {n.icon}
                    <span className="truncate">{n.label}</span>
                  </button>
                );
              })}
            </Fragment>
          ))}
        </nav>
        <SidebarStatus onBridge={() => go("sensors")} />
      </aside>
      <main className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <GuardBanner />
        <TurboBanner />
        <BrightnessTrouble />
        <LoadProblemBanner />
        <OsdBlockedBanner />
        <RivalsBanner />
        <UpdateBanner />
        <div key={page} className="page-in flex min-h-0 flex-1 flex-col px-7 pb-6 pt-6">
          <ErrorBoundary>
            {page === "dashboard" && <Dashboard onOpen={go} />}
            {page === "network" && <Network />}
            {page === "hardware" && <Hardware />}
            {page === "sensors" && <Sensors />}
            {page === "telemetry" && <Telemetry />}
            {page === "lighting" && <Lighting />}
            {page === "games" && <Games />}
            {page === "sessions" && <Sessions />}
            {page === "processes" && <Processes />}
            {page === "profiles" && <Profiles />}
            {page === "benchmark" && <Benchmark />}
            {page === "osd" && <OsdPage />}
            {page === "settings" && <SettingsPage />}
          </ErrorBoundary>
        </div>
      </main>
      <Welcome />
    </div>
  );
}

/** Keeps this window's language in step with Settings.language (reloads when it changes). */
function useLanguageSync() {
  const [settings] = useSettings();
  const want = settings?.language;
  useEffect(() => {
    if ((want === "tr" || want === "en") && want !== getLang()) setLang(want);
  }, [want]);
}

export default function App() {
  const isPanel = window.location.hash === "#/panel";
  const isOverlay = window.location.hash === "#/overlay";
  useEffect(() => {
    initTelemetry();
  }, []);
  useLanguageSync();
  // The OSD window shows nothing but the overlay itself (no toasts, no chrome).
  if (isOverlay) return <OverlayWindow />;
  return (
    <>
      {isPanel ? <TelemetryPanel standalone /> : <MainApp />}
      <Toasts />
    </>
  );
}
