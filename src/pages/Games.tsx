import { useState } from "react";
import { AppWindow, Gamepad2, Palette, Plus, RefreshCw, ScrollText, Trash2, X, Zap } from "lucide-react";
import { GameLookModal } from "../components/GameLookModal";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errText, events } from "../lib/api";
import { call, toast, useEvent, useHardware, useSettings, usePoll } from "../lib/store";
import { PRIORITIES, fanPresetLabel, fmtClock, maskCount } from "../lib/format";
import type { CoreGroup, Game, GameLook, GameSource, OptimizerState, PowerPlan, PriorityClass } from "../lib/types";
import { Badge, Btn, Empty, Input, Notice, PageHeader, Select, cx } from "../components/ui";
import { Group, Row, SwitchRow } from "../components/SettingsRows";
import { Sections, useSection } from "../components/Sections";
import { t, tb } from "../lib/i18n";

const SRC: Record<GameSource, { label: string; tone: "accent" | "blue" | "warn" | "ok" | "dim" }> = {
  steam: { label: "Steam", tone: "blue" },
  epic: { label: "Epic", tone: "dim" },
  gog: { label: "GOG", tone: "warn" },
  xbox: { label: "Xbox", tone: "ok" },
  manual: { label: t("Manuel"), tone: "accent" },
};

const BG_SUGGEST = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "discord.exe", "com.docker.backend.exe", "vmmem", "code.exe", "spotify.exe", "onedrive.exe", "teams.exe"];

type SectionId = "library" | "mode" | "background" | "log";

/** What a game has of its own, in a few words; null = it follows the usual settings. */
function lookText(look: GameLook | undefined): string | null {
  if (!look) return null;
  const parts = [look.fanPreset !== "none" && t("Fan: {name}", { name: fanPresetLabel(look.fanPreset) }), look.rgb && t("kendi ışığı")].filter(Boolean);
  return parts.length ? parts.join(", ") : null;
}

export default function Games() {
  const [chosen, choose] = useSection<SectionId>("pcm.gamesSection", "library");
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

  const all = games.data ?? [];
  const list = all.filter((g) => !q || g.name.toLowerCase().includes(q.toLowerCase()));
  const cpu = hw?.cpu;
  const cores = (mask: string | null | undefined, unnamed: string) => {
    const group: CoreGroup | undefined = cpu?.groups.find((g) => g.mask === mask);
    return t("{group}, {n} mantıksal çekirdek", { group: group ? tb(group.label) : unnamed, n: maskCount(mask) });
  };
  const session = opt.data?.session ?? null;
  const on = settings?.autoOptimize ?? true;

  const library = () => (
    <Group title={t("{n} oyun", { n: list.length })}>
      {list.map((g) => {
        const look = lookText(settings?.gameLooks?.[g.id]);
        return (
          <div key={g.id} className="group flex items-center gap-3 px-4 py-2.5 first:rounded-t-xl last:rounded-b-xl hover:bg-panel2/40">
            <span className={cx("size-1.5 shrink-0 rounded-full", g.running ? "pulse bg-accent" : "bg-line2")} />
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="truncate text-[13px] font-medium">{g.name}</span>
                <Badge tone={SRC[g.source]?.tone ?? "dim"}>{SRC[g.source]?.label ?? g.source}</Badge>
                {g.running && <Badge tone="accent">{t("Çalışıyor")}</Badge>}
              </div>
              <div className="selectable truncate text-[11px] text-faint">{g.exe ?? g.installDir}</div>
            </div>
            <Btn
              small
              variant="ghost"
              className="opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
              aria-label={t("Listeden kaldır")}
              title={g.source === "manual" ? t("Listeden kaldır") : t("Listeden kaldır (oyunlar yeniden taranınca geri gelir)")}
              onClick={() => void call(api.removeGame(g.id)).then(() => games.refresh())}
            >
              <Trash2 />
            </Btn>
            <Btn small title={t("Bu oyunun fan ve aydınlatma profili")} className={look ? "text-accent!" : "text-dim!"} onClick={() => setLookFor(g)}>
              <Palette /> {look ?? t("Fan ve ışık")}
            </Btn>
          </div>
        );
      })}
      {!list.length && (
        <Empty>
          {games.error
            ? tb(games.error)
            : all.length
              ? t("“{q}” ile eşleşen oyun yok.", { q })
              : t("Oyun bulunamadı. “Oyunları tara” ile Steam, Epic, GOG ve Xbox kütüphanelerini tarayın veya .exe ekleyin.")}
        </Empty>
      )}
    </Group>
  );

  const missing = <Empty>{t("Ayarlar yüklenemedi")}</Empty>;

  const mode = () =>
    !settings ? missing : (
      <>
        {session && (
          <Group title={t("Şu an")}>
            <Row label={<span className="font-medium">{session.gameName}</span>} hint={t("{time} saatinden beri oyun modunda", { time: fmtClock(session.startedAt) })} />
            {session.actions.length > 0 && (
              <ul className="flex flex-col gap-1 px-4 py-3 text-xs leading-snug text-dim">
                {session.actions.map((a, i) => (
                  <li key={i}>{tb(a)}</li>
                ))}
              </ul>
            )}
          </Group>
        )}
        <Group>
          <SwitchRow
            checked={settings.autoOptimize}
            onChange={(v) => update({ autoOptimize: v })}
            label={t("Otomatik oyun modu")}
            hint={
              on
                ? t("Oyun başlayınca aşağıdaki ayarları, arka plan ayarlarını ve oyunun fan ve ışık profilini uygular; oyun kapanınca geri alır.")
                : t("Kapalıyken aşağıdaki ayarlar, arka plan ayarları ve oyunların fan ve ışık profilleri uygulanmaz.")
            }
          />
        </Group>
        <div className={cx("flex flex-col gap-6 transition-opacity duration-150", !on && "opacity-50")}>
          <Group title={t("Oyun sırasında")}>
            <Row label={t("Güç planı")} hint={t("Oyun sırasında geçilecek Windows güç planı")}>
              <Select
                className="w-52"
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
            </Row>
            <SwitchRow
              checked={settings.blockWinKeyInGame ?? false}
              onChange={(v) => update({ blockWinKeyInGame: v })}
              label={t("Oyunda Windows tuşunu kilitle")}
              hint={t("Oyun ön plandayken Windows tuşu yanlışlıkla Başlat menüsünü açmaz; Alt+Tab ile çıkınca tuş yeniden çalışır.")}
            />
            <SwitchRow
              checked={settings.muteNotificationsInGame ?? false}
              onChange={(v) => update({ muteNotificationsInGame: v })}
              label={t("Oyunda bildirimleri sustur")}
              hint={t("Oyun boyunca Windows uygulama bildirimlerini kapatır, oyun bitince eski haline getirir. Bildirimler zaten kapalıysa dokunmaz.")}
            />
          </Group>
          <Group title={t("İşlemci")}>
            <Row label={t("Oyun önceliği")} hint={t("Yüksek öncelikte işlemci önce oyuna çalışır.")}>
              <Select<PriorityClass> className="w-52" value={settings.gamePriority} onChange={(v) => update({ gamePriority: v })} options={PRIORITIES.filter((p) => p.value !== "idle" && p.value !== "belowNormal" && p.value !== "realtime")} />
            </Row>
            <SwitchRow
              checked={settings.pinGameToPreferred && !!cpu?.gameMask}
              disabled={!cpu?.gameMask}
              onChange={(v) => update({ pinGameToPreferred: v })}
              label={t("Oyunu tercih edilen çekirdeklere sabitle")}
              hint={cpu?.gameMask ? cores(cpu.gameMask, t("Tercih edilen grup")) : t("Bu işlemcide ayrık çekirdek grubu yok (tek CCD / tekdüze); yalnızca öncelik optimizasyonu uygulanır.")}
            />
          </Group>
        </div>
      </>
    );

  const background = () =>
    !settings ? missing : (
      <>
        {!on && (
          <Notice tone="accent">
            <div className="flex items-center gap-4">
              <span className="min-w-0 flex-1">{t("Otomatik oyun modu kapalı; bu ayarlar şu an uygulanmıyor.")}</span>
              <Btn small onClick={() => update({ autoOptimize: true })}>
                {t("Oyun modunu aç")}
              </Btn>
            </div>
          </Notice>
        )}
        <Group title={t("Oyun sırasında")} note={t("Yalnızca aşağıdaki uygulamalara uygulanır; oyun kapanınca eski hallerine dönerler.")}>
          <Row label={t("Arka plan önceliği")} hint={t("Düşük öncelikli uygulamalar işlemciyi oyundan sonra kullanır.")}>
            <Select<PriorityClass>
              className="w-52"
              value={settings.backgroundPriority}
              onChange={(v) => update({ backgroundPriority: v })}
              options={[
                { value: "normal", label: t("Değiştirme") },
                { value: "belowNormal", label: t("Normalin Altı") },
                { value: "idle", label: t("Boşta") },
              ]}
            />
          </Row>
          <SwitchRow
            checked={settings.pinBackground && !!cpu?.backgroundMask}
            disabled={!cpu?.backgroundMask}
            onChange={(v) => update({ pinBackground: v })}
            label={t("Arka planı ikincil çekirdeklere sabitle")}
            hint={cpu?.backgroundMask ? cores(cpu.backgroundMask, t("İkincil grup")) : t("Bu işlemcide ikincil çekirdek grubu (CCD1 / E-Core) yok.")}
          />
        </Group>
        <Group title={t("Uygulamalar")}>
          <div className="flex flex-wrap gap-1.5 px-4 py-3">
            {settings.backgroundApps.map((a) => (
              <span key={a} className="num inline-flex h-7 items-center gap-1.5 rounded-lg border border-line2 bg-panel2 pl-2.5 pr-1 text-xs">
                {a}
                <button
                  type="button"
                  aria-label={t("{name} uygulamasını çıkar", { name: a })}
                  className="flex size-5 cursor-pointer items-center justify-center rounded text-faint hover:text-hot"
                  onClick={() => update({ backgroundApps: settings.backgroundApps.filter((x) => x !== a) })}
                >
                  <X className="size-3" />
                </button>
              </span>
            ))}
            {!settings.backgroundApps.length && <span className="text-xs text-dim">{t("Liste boş")}</span>}
          </div>
          <div className="flex flex-col gap-2.5 px-4 py-3">
            <div className="flex gap-2">
              <Input className="flex-1" aria-label={t("Uygulama")} placeholder={t("ör. chrome.exe")} value={bgInput} onChange={(e) => setBgInput(e.target.value)} onKeyDown={(e) => e.key === "Enter" && addBg(bgInput)} />
              <Btn onClick={() => addBg(bgInput)} disabled={!bgInput.trim()}>
                <Plus /> {t("Ekle")}
              </Btn>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {BG_SUGGEST.filter((s) => !settings.backgroundApps.includes(s)).map((s) => (
                <button key={s} type="button" onClick={() => addBg(s)} className="num h-6 cursor-pointer rounded-lg border border-dashed border-line2 px-2 text-[11px] text-dim hover:border-accent/50 hover:text-accent">
                  + {s}
                </button>
              ))}
            </div>
          </div>
        </Group>
      </>
    );

  const log = () => (
    <Group>
      {[...(opt.data?.log ?? [])].reverse().map((l, i) => (
        <div key={i} className="selectable flex gap-3 px-4 py-2 text-xs">
          <span className="num shrink-0 text-faint">{fmtClock(l.t)}</span>
          <span className={l.level === "error" ? "text-hot" : l.level === "warn" ? "text-warn" : "text-dim"}>{tb(l.msg)}</span>
        </div>
      ))}
      {!opt.data?.log.length && <Empty>{t("Oyun modunun yaptığı değişiklikler burada listelenir.")}</Empty>}
    </Group>
  );

  const onLibrary = chosen === "library";
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Oyunlar")}
        sub={t("Kurulu oyunlar ve akıllı oyun modu")}
        right={
          onLibrary && (
            <>
              <Input placeholder={t("Ara…")} aria-label={t("Ara…")} value={q} onChange={(e) => setQ(e.target.value)} className="w-40" />
              <Btn onClick={() => void addManual()}>
                <Plus /> {t(".exe ekle")}
              </Btn>
              <Btn variant="primary" disabled={scanning} onClick={() => void scan()}>
                <RefreshCw className={scanning ? "animate-spin" : ""} /> {scanning ? t("Taranıyor…") : t("Oyunları tara")}
              </Btn>
            </>
          )
        }
      />
      <Sections<SectionId>
        label={t("Oyunlar")}
        chosen={chosen}
        onChoose={choose}
        sections={[
          { id: "library", label: t("Kütüphane"), icon: <Gamepad2 />, body: library },
          {
            id: "mode",
            label: t("Oyun modu"),
            icon: <Zap />,
            badge: settings && <Badge tone={session ? "accent" : on ? "ok" : "dim"}>{session ? t("Aktif") : on ? t("Bekliyor") : t("Kapalı")}</Badge>,
            body: mode,
          },
          { id: "background", label: t("Arka plan uygulamaları"), icon: <AppWindow />, body: background },
          { id: "log", label: t("Günlük"), icon: <ScrollText />, body: log },
        ]}
      />
      {lookFor && <GameLookModal game={lookFor} onClose={() => setLookFor(null)} />}
    </div>
  );
}
