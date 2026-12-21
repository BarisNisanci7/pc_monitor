import { useState } from "react";
import { Gamepad2, Palette, Plus, RefreshCw, ScrollText, SlidersHorizontal, Trash2, X, Zap } from "lucide-react";
import { GameLookModal } from "../components/GameLookModal";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errText, events } from "../lib/api";
import { call, toast, useEvent, useHardware, useSettings, usePoll } from "../lib/store";
import { PRIORITIES, fmtClock, maskCount } from "../lib/format";
import type { Game, GameSource, OptimizerState, PowerPlan, PriorityClass } from "../lib/types";
import { Badge, Btn, Card, Empty, Field, Input, PageHeader, Select, Toggle } from "../components/ui";
import { t, tb } from "../lib/i18n";

const SRC: Record<GameSource, { label: string; tone: "accent" | "blue" | "warn" | "ok" | "dim" }> = {
  steam: { label: "Steam", tone: "blue" },
  epic: { label: "Epic", tone: "dim" },
  gog: { label: "GOG", tone: "warn" },
  xbox: { label: "Xbox", tone: "ok" },
  manual: { label: t("Manuel"), tone: "accent" },
};

const BG_SUGGEST = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "discord.exe", "com.docker.backend.exe", "vmmem", "code.exe", "spotify.exe", "onedrive.exe", "teams.exe"];

export default function Games() {
  const hw = useHardware();
  const [settings, update] = useSettings();
  const games = usePoll<Game[]>(() => api.listGames(), null);
  const opt = usePoll<OptimizerState>(() => api.optimizerState(), 5000);
  const plans = usePoll<PowerPlan[]>(() => api.listPowerPlans(), null);
  const [scanning, setScanning] = useState(false);
  const [q, setQ] = useState("");
  const [lookFor, setLookFor] = useState<Game | null>(null);
  const [bgInput, setBgInput] = useState("");

  useEvent<Game[]>(events.games, (g) => games.setData(g));
  useEvent<OptimizerState>(events.optimizer, (s) => opt.setData(s));

  const scan = async () => {
    setScanning(true);
    const g = await call(api.scanGames());
    if (g) {
      games.setData(g);
      toast(t("{n} oyun bulundu", { n: g.length }), "ok");
    }
    setScanning(false);
  };

  const addManual = async () => {
    try {
      const path = await open({ multiple: false, directory: false, filters: [{ name: t("Uygulama"), extensions: ["exe"] }] });
      if (!path || Array.isArray(path)) return;
      const g = await call(api.addManualGame(path, null));
      if (g) {
        toast(t("{name} eklendi", { name: g.name }), "ok");
        void games.refresh();
      }
    } catch (e) {
      toast(errText(e), "error");
    }
  };

  const addBg = (name: string) => {
    const n = name.trim().toLowerCase();
    if (!n || !settings || settings.backgroundApps.includes(n)) return;
    update({ backgroundApps: [...settings.backgroundApps, n] });
    setBgInput("");
  };

  const list = (games.data ?? []).filter((g) => !q || g.name.toLowerCase().includes(q.toLowerCase()));
  const cpu = hw?.cpu;
  const gameGroup = cpu?.gameMask ? cpu.groups.find((g) => g.mask === cpu.gameMask) : undefined;
  const bgGroup = cpu?.backgroundMask ? cpu.groups.find((g) => g.mask === cpu.backgroundMask) : undefined;
  const session = opt.data?.session ?? null;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Oyunlar")}
        sub={t("Kurulu oyunlar ve akıllı oyun modu")}
        right={
          <>
            <Btn onClick={() => void addManual()}>
              <Plus /> {t(".exe ekle")}
            </Btn>
            <Btn variant="primary" disabled={scanning} onClick={() => void scan()}>
              <RefreshCw className={scanning ? "animate-spin" : ""} /> {scanning ? t("Taranıyor…") : t("Oyunları tara")}
            </Btn>
          </>
        }
      />
      <div className="grid min-h-0 flex-1 grid-cols-12 gap-4">
        <Card
          title={t("Kütüphane ({n})", { n: list.length })}
          icon={<Gamepad2 />}
          className="col-span-12 lg:col-span-7"
          bodyClass="overflow-auto p-0"
          right={<Input placeholder={t("Ara…")} value={q} onChange={(e) => setQ(e.target.value)} className="h-7 w-40" />}
        >
          {list.length ? (
            list.map((g) => (
              <div key={g.id} className="group flex items-center gap-2 border-b border-line/60 px-4 py-2 last:border-0 hover:bg-panel2/40">
                <span className={`size-1.5 shrink-0 rounded-full ${g.running ? "pulse bg-accent" : "bg-line2"}`} />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[13px] font-medium">{g.name}</span>
                    <Badge tone={SRC[g.source]?.tone ?? "dim"}>{SRC[g.source]?.label ?? g.source}</Badge>
                    {g.running && <Badge tone="accent">{t("Çalışıyor")}</Badge>}
                    {settings?.gameLooks?.[g.id] && <Badge tone="blue">{t("Kendi profili")}</Badge>}
                  </div>
                  <div className="selectable truncate text-[11px] text-faint">{g.exe ?? g.installDir}</div>
                </div>
                <Btn small variant="ghost" className="opacity-0 group-hover:opacity-100" title={t("Bu oyunun fan ve aydınlatma profili")} onClick={() => setLookFor(g)}>
                  <Palette />
                </Btn>
                <Btn
                  small
                  variant="ghost"
                  className="opacity-0 group-hover:opacity-100"
                  title={t("Listeden kaldır")}
                  onClick={() => void call(api.removeGame(g.id)).then(() => games.refresh())}
                >
                  <Trash2 />
                </Btn>
              </div>
            ))
          ) : (
            <Empty>{games.error ? tb(games.error) : t("Oyun bulunamadı. “Oyunları tara” ile Steam, Epic, GOG ve Xbox kütüphanelerini tarayın veya .exe ekleyin.")}</Empty>
          )}
        </Card>

        <div className="col-span-12 flex min-h-0 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0 lg:col-span-5">
          <Card title={t("Oyun Modu Oturumu")} icon={<Zap />} right={<Badge tone={session ? "accent" : opt.data?.enabled ? "ok" : "dim"}>{session ? t("Aktif") : opt.data?.enabled ? t("Bekliyor") : t("Kapalı")}</Badge>}>
            {session ? (
              <div className="flex flex-col gap-1.5 text-[13px]">
                <div className="flex items-center gap-2">
                  <span className="pulse size-2 rounded-full bg-accent" />
                  <span className="truncate font-medium">{session.gameName}</span>
                  <span className="num ml-auto text-[11px] text-faint">{fmtClock(session.startedAt)} · PID {session.pids.join(", ")}</span>
                </div>
                <ul className="list-inside list-disc text-xs leading-relaxed text-dim">
                  {session.actions.map((a, i) => (
                    <li key={i}>{tb(a)}</li>
                  ))}
                </ul>
              </div>
            ) : (
              <div className="text-[13px] text-dim">{t("Bir oyun başladığında optimizasyonlar otomatik uygulanır ve oyun kapanınca geri alınır.")}</div>
            )}
          </Card>

          <Card title={t("Optimizasyon Ayarları")} icon={<SlidersHorizontal />}>
            {settings ? (
              <div className="flex flex-col">
                <Toggle checked={settings.autoOptimize} onChange={(v) => update({ autoOptimize: v })} label={t("Otomatik oyun modu")} hint={t("Oyun algılandığında aşağıdaki ayarları uygula, kapanınca geri yükle.")} />
                <Field label={t("Güç planı")} hint={t("Oyun sırasında geçilecek Windows güç planı")}>
                  <Select
                    className="w-48"
                    value={settings.powerPlanOnGame}
                    onChange={(v) => update({ powerPlanOnGame: v })}
                    options={[
                      { value: "none", label: t("Değiştirme") },
                      ...(plans.data ?? []).map((p) => ({ value: p.guid, label: p.active ? t("{name} (etkin)", { name: p.name }) : p.name })),
                      ...(settings.powerPlanOnGame !== "none" && !(plans.data ?? []).some((p) => p.guid === settings.powerPlanOnGame)
                        ? [{ value: settings.powerPlanOnGame, label: settings.powerPlanOnGame }]
                        : []),
                    ]}
                  />
                </Field>
                <Toggle
                  checked={settings.blockWinKeyInGame ?? false}
                  onChange={(v) => update({ blockWinKeyInGame: v })}
                  label={t("Oyunda Windows tuşunu kilitle")}
                  hint={t("Oyun ön plandayken Windows tuşu yanlışlıkla Başlat menüsünü açmaz; Alt+Tab ile çıkınca tuş yeniden çalışır.")}
                />
                <Toggle
                  checked={settings.muteNotificationsInGame ?? false}
                  onChange={(v) => update({ muteNotificationsInGame: v })}
                  label={t("Oyunda bildirimleri sustur")}
                  hint={t("Oyun boyunca Windows uygulama bildirimlerini kapatır, oyun bitince eski haline getirir. Bildirimler zaten kapalıysa dokunmaz.")}
                />
                <Field label={t("Oyun önceliği")}>
                  <Select<PriorityClass> className="w-48" value={settings.gamePriority} onChange={(v) => update({ gamePriority: v })} options={PRIORITIES.filter((p) => p.value !== "idle" && p.value !== "belowNormal" && p.value !== "realtime")} />
                </Field>
                <Toggle
                  checked={settings.pinGameToPreferred && !!cpu?.gameMask}
                  disabled={!cpu?.gameMask}
                  onChange={(v) => update({ pinGameToPreferred: v })}
                  label={t("Oyunu tercih edilen çekirdeklere sabitle")}
                  hint={
                    cpu?.gameMask
                      ? t("{group} · {n} mantıksal çekirdek ({mask})", { group: gameGroup ? tb(gameGroup.label) : t("Tercih edilen grup"), n: maskCount(cpu.gameMask), mask: cpu.gameMask })
                      : t("Bu işlemcide ayrık çekirdek grubu yok (tek CCD / tekdüze); yalnızca öncelik optimizasyonu uygulanır.")
                  }
                />
                <div className="my-2 border-t border-line" />
                <div className="mb-1 text-[13px]">{t("Arka plan uygulamaları")}</div>
                <div className="mb-1.5 flex flex-wrap gap-1">
                  {settings.backgroundApps.map((a) => (
                    <span key={a} className="num inline-flex items-center gap-1 rounded-lg border border-line2 bg-panel2 px-1.5 py-0.5 text-[11px]">
                      {a}
                      <button type="button" className="cursor-pointer text-faint hover:text-hot" onClick={() => update({ backgroundApps: settings.backgroundApps.filter((x) => x !== a) })}>
                        <X className="size-3" />
                      </button>
                    </span>
                  ))}
                  {!settings.backgroundApps.length && <span className="text-xs text-faint">{t("Liste boş")}</span>}
                </div>
                <div className="flex gap-1.5">
                  <Input className="flex-1" placeholder={t("ör. chrome.exe")} value={bgInput} onChange={(e) => setBgInput(e.target.value)} onKeyDown={(e) => e.key === "Enter" && addBg(bgInput)} />
                  <Btn onClick={() => addBg(bgInput)}>
                    <Plus /> {t("Ekle")}
                  </Btn>
                </div>
                <div className="mt-1.5 flex flex-wrap gap-1">
                  {BG_SUGGEST.filter((s) => !settings.backgroundApps.includes(s)).map((s) => (
                    <button key={s} type="button" onClick={() => addBg(s)} className="num cursor-pointer rounded-lg border border-dashed border-line2 px-1.5 py-0.5 text-[11px] text-faint hover:border-accent/50 hover:text-accent">
                      + {s}
                    </button>
                  ))}
                </div>
                <Field label={t("Arka plan önceliği")}>
                  <Select<PriorityClass>
                    className="w-48"
                    value={settings.backgroundPriority}
                    onChange={(v) => update({ backgroundPriority: v })}
                    options={[
                      { value: "normal", label: t("Değiştirme") },
                      { value: "belowNormal", label: t("Normalin Altı") },
                      { value: "idle", label: t("Boşta") },
                    ]}
                  />
                </Field>
                <Toggle
                  checked={settings.pinBackground && !!cpu?.backgroundMask}
                  disabled={!cpu?.backgroundMask}
                  onChange={(v) => update({ pinBackground: v })}
                  label={t("Arka planı ikincil çekirdeklere sabitle")}
                  hint={
                    cpu?.backgroundMask
                      ? t("{group} · {n} mantıksal çekirdek ({mask})", { group: bgGroup ? tb(bgGroup.label) : t("İkincil grup"), n: maskCount(cpu.backgroundMask), mask: cpu.backgroundMask })
                      : t("Bu işlemcide ikincil çekirdek grubu (CCD1 / E-Core) yok.")
                  }
                />
              </div>
            ) : (
              <Empty>{t("Ayarlar yüklenemedi")}</Empty>
            )}
          </Card>

          <Card title={t("Optimizasyon Günlüğü")} icon={<ScrollText />} bodyClass="max-h-64 overflow-auto p-0">
            {opt.data?.log.length ? (
              [...opt.data.log].reverse().map((l, i) => (
                <div key={i} className="selectable flex gap-2 border-b border-line/50 px-4 py-2 text-xs last:border-0">
                  <span className="num shrink-0 text-faint">{fmtClock(l.t)}</span>
                  <span className={l.level === "error" ? "text-hot" : l.level === "warn" ? "text-warn" : "text-dim"}>{tb(l.msg)}</span>
                </div>
              ))
            ) : (
              <Empty>{t("Henüz kayıt yok")}</Empty>
            )}
          </Card>
        </div>
      </div>
      {lookFor && <GameLookModal game={lookFor} onClose={() => setLookFor(null)} />}
    </div>
  );
}
