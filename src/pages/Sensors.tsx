import { useEffect, useMemo, useState } from "react";
import { ChevronDown, Fan, Gauge, Plus, ShieldAlert, SlidersHorizontal, Square, Thermometer, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { call, patchSettingsLocal, reloadSettings, stopBridge, useBridge, useLatest, usePoll, useSettings } from "../lib/store";
import { FAN_PRESETS, fmt, sensorDigits, sensorUnit, tempColor } from "../lib/format";
import { HOTTEST } from "../lib/types";
import type { BridgeState, BridgeStatus, CpuLimits, FanControl, FanCurve, FanInfo, FanMode, FanPreset, FanTestView, LimitPair, LimitReason, Sensor } from "../lib/types";
import { CurveEditor } from "../components/charts";
import { FanTools, hasMessage } from "../components/FanTools";
import { StartBridge } from "../components/BridgeStatus";
import { NightFanLimit } from "../components/NightFanLimit";
import { Badge, Btn, Card, Empty, Input, Notice, PageHeader, Segmented, Select, Toggle, cx } from "../components/ui";
import { locale, t, tb } from "../lib/i18n";

const STATUS: Record<BridgeStatus, { label: string; tone: "ok" | "warn" | "hot" | "dim" }> = {
  running: { label: t("Çalışıyor"), tone: "ok" },
  starting: { label: t("Başlatılıyor"), tone: "warn" },
  stopped: { label: t("Kapalı"), tone: "dim" },
  error: { label: t("Hata"), tone: "hot" },
  missing: { label: t("Bulunamadı"), tone: "hot" },
};

const DEFAULT_POINTS: [number, number][] = [
  [40, 25],
  [60, 40],
  [75, 65],
  [88, 100],
];

/** One Precision Boost limit: live value against the configured limit. */
function LimitBar({ label, desc, unit, pair, digits = 0 }: { label: string; desc: string; unit: string; pair: LimitPair; digits?: number }) {
  const p = pair.limit > 0 ? Math.min(100, Math.max(0, (pair.value / pair.limit) * 100)) : 0;
  const color = p >= 95 ? "var(--color-hot)" : p >= 80 ? "var(--color-warn)" : "var(--color-accent)";
  return (
    <div className="min-w-56 flex-1">
      <div className="mb-1 flex items-baseline justify-between gap-2">
        <span className="text-[13px] font-semibold" title={desc}>
          {label}
        </span>
        <span className="num text-sm">
          <span style={{ color }}>{fmt(pair.value, digits)}</span>
          <span className="text-faint"> / {fmt(pair.limit, 0, " " + unit)}</span>
        </span>
      </div>
      <div className="h-2 overflow-hidden rounded-full bg-panel2">
        <div className="h-full rounded-full transition-all duration-500" style={{ width: `${p}%`, background: color }} />
      </div>
      <div className="mt-1 flex justify-between text-[11px] text-faint">
        <span>{desc}</span>
        <span className="num">{locale() === "en-US" ? `${p.toFixed(0)}%` : `%${p.toFixed(0)}`}</span>
      </div>
    </div>
  );
}

const REASON_LABEL: Record<LimitReason, string> = {
  pl1: t("PL1 (uzun süreli güç)"),
  pl2: t("PL2 (kısa süreli güç)"),
  thermal: t("Sıcaklık"),
  prochot: t("PROCHOT (harici ısıl sinyal)"),
};

function CpuLimitsCard({ limits }: { limits: CpuLimits }) {
  if (limits.vendor === "intel") {
    return (
      <Card title={t("İşlemci Güç Limitleri (Intel)")} icon={<Gauge />} bodyClass="flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-2 text-[13px]">
          <span className="text-dim">{t("Şu an sınırlayan:")}</span>
          {limits.reasons.length ? (
            limits.reasons.map((r) => (
              <Badge key={r} tone={r === "thermal" || r === "prochot" ? "hot" : "warn"}>
                {REASON_LABEL[r] ?? r}
              </Badge>
            ))
          ) : (
            <Badge tone="ok">{t("Yok")}</Badge>
          )}
          {limits.locked && <Badge tone="dim">{t("BIOS kilitli")}</Badge>}
        </div>
        {limits.observedCapW != null && (
          <Notice tone="warn">
            {t("Tam yükte paket gücü")} <b>~{fmt(limits.observedCapW, 0)} W</b>
            {t("'ta sabit kalıyor; bu, okunabilen limitlerin altında. Dizüstü gücü ayrıca (EC ya da üretici yazılımı üzerinden) sınırlıyor; işlemcinin fiilen kullanabildiği güç bu.")}
          </Notice>
        )}
        <div className="flex flex-wrap gap-6">
          {limits.pl1 && (
            <LimitBar
              label="PL1"
              unit="W"
              desc={`${t("Uzun süreli güç")}${limits.pl1WindowS ? ` · τ ${fmt(limits.pl1WindowS, 0)} ${t("sn")}` : ""}${limits.pl1Enabled === false ? ` · ${t("kapalı")}` : ""}`}
              pair={limits.pl1}
              digits={1}
            />
          )}
          {limits.pl2 && (
            <LimitBar label="PL2" unit="W" desc={`${t("Kısa süreli (boost) güç")}${limits.pl2Enabled === false ? ` · ${t("kapalı")}` : ""}`} pair={limits.pl2} digits={1} />
          )}
          {limits.thm && <LimitBar label={t("Sıcaklık")} unit="°C" desc={t("TjMax (ofset dahil)")} pair={limits.thm} digits={0} />}
        </div>
        {(limits.msr || limits.mmio || limits.ec) && (
          <div className="num flex flex-wrap gap-x-6 gap-y-1 text-[11px] text-dim">
            <span>
              MSR: PL1 {limits.msr ? fmt(limits.msr.pl1, 0) : "—"} W · PL2 {limits.msr ? fmt(limits.msr.pl2, 0) : "—"} W
            </span>
            <span>
              MMIO:{" "}
              {limits.mmio ? (
                <>
                  PL1 {limits.mmio.pl1Enabled ? fmt(limits.mmio.pl1, 0) + " W" : t("kapalı")} · PL2 {limits.mmio.pl2Enabled ? fmt(limits.mmio.pl2, 0) + " W" : t("kapalı")}
                </>
              ) : (
                t("okunamadı")
              )}
            </span>
            {limits.ec && (
              <span>
                {t("EC (üretici güç modu)")}: PL1 {fmt(limits.ec.pl1, 0)} W · PL2 {fmt(limits.ec.pl2, 0)} W
                {limits.ec.pl4 != null ? ` · PL4 ${fmt(limits.ec.pl4, 0)} W` : ""}
              </span>
            )}
          </div>
        )}
        <div className="text-[11px] text-faint">
          {t("Çubuklar anlık paket gücünü etkin limitle karşılaştırır: MSR, MMIO ve (varsa) dizüstünün EC'sinde tutulan limitlerin en düşüğü. Yükte önce PL2'ye kadar çıkar, τ süresinin ortalaması PL1'i aşınca PL1'e iner. Bazı dizüstüler gücü EC üzerinden ayrıca kısar; bu limit okunamaz ve \"şu an sınırlayan\" kısmında da görünmeyebilir, ancak tam yükte güç sabit kalırsa kart bunu gözlenen limit olarak bildirir.")}
        </div>
      </Card>
    );
  }
  return (
    <Card title={t("İşlemci Güç Limitleri (Precision Boost)")} icon={<Gauge />} bodyClass="flex flex-col gap-3">
      <div className="flex flex-wrap gap-6">
        {limits.ppt && <LimitBar label="PPT" unit="W" desc={t("Paket gücü")} pair={limits.ppt} digits={1} />}
        {limits.tdc && <LimitBar label="TDC" unit="A" desc={t("Sürekli akım")} pair={limits.tdc} digits={1} />}
        {limits.edc && <LimitBar label="EDC" unit="A" desc={t("Tepe akım")} pair={limits.edc} digits={1} />}
        {limits.thm && <LimitBar label={t("Sıcaklık")} unit="°C" desc={t("Isıl sınır")} pair={limits.thm} digits={1} />}
      </div>
      <div className="text-[11px] text-faint">
        {t("İşlemci bu limitlerden birine dayandığında boost frekansı düşer. Değerler AMD SMU güç tablosundan salt okunur (tablo {version}); limitler BIOS'taki PBO ayarlarından gelir.", { version: limits.tableVersion })}
      </div>
    </Card>
  );
}

function FanCard({
  control,
  curve,
  tempSensors,
  hottest,
  info,
  test,
  onChanged,
  onTest,
  locked,
}: {
  control: FanControl;
  curve: FanCurve | undefined;
  tempSensors: Sensor[];
  /** The hotter of CPU and GPU, °C. */
  hottest: number | null;
  info: FanInfo | undefined;
  test: FanTestView | null;
  onChanged: () => void;
  onTest: () => void;
  /** A fan preset is chosen: per-fan settings do not apply, so only the state is shown. */
  locked: boolean;
}) {
  const [mode, setMode] = useState<FanMode>(curve?.enabled ? "curve" : control.mode);
  const [manual, setManual] = useState<number>(Math.round(control.percent ?? 50));
  const [draft, setDraft] = useState<FanCurve>(
    curve ?? { controlId: control.id, enabled: true, sourceSensorId: HOTTEST, points: DEFAULT_POINTS, hysteresisC: 3 },
  );
  const [dirty, setDirty] = useState(false);
  const [open, setOpen] = useState(false);
  const [tools, setTools] = useState(false);

  // follow backend state unless the user is mid-edit
  useEffect(() => {
    if (!dirty) setMode(curve?.enabled ? "curve" : control.mode);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [control.mode, curve?.enabled]);
  // the saved curve may arrive after the fan itself
  useEffect(() => {
    if (!dirty && curve) setDraft(curve);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [curve]);

  const switchMode = async (m: FanMode) => {
    if (m === "curve" && mode === "curve") {
      setOpen((o) => !o);
      return;
    }
    setMode(m);
    if (m === "auto") {
      setDirty(false);
      if (curve) await call(api.deleteFanCurve(control.id));
      await call(api.fanAuto(control.id), t("{name}: otomatik", { name: control.name }));
      onChanged();
    } else if (m === "manual") {
      setDirty(false);
      if (curve) await call(api.deleteFanCurve(control.id));
      await call(api.fanSet(control.id, manual));
      onChanged();
    } else {
      setDirty(true); // curve is applied when saved
      setOpen(true);
    }
  };

  const saveCurve = async () => {
    if (!draft.sourceSensorId) return;
    const pts = [...draft.points].sort((a, b) => a[0] - b[0]);
    await call(api.saveFanCurve({ ...draft, points: pts, enabled: true, controlId: control.id }), t("Fan eğrisi kaydedildi"));
    setDirty(false);
    onChanged();
  };

  const upd = (patch: Partial<FanCurve>) => {
    setDraft((d) => ({ ...d, ...patch }));
    setDirty(true);
  };
  const testing = test?.running?.id === control.id;
  const told = test?.ended?.id === control.id && hasMessage(test.ended.outcome);
  const showTools = tools || testing || told;
  const toggleTools = () => {
    setTools(!showTools);
    if (told) void api.stopFanTest().then(onTest, () => {});
  };
  // A setting between zero and this one keeps the fan turning but cannot start it.
  const starts = info?.startPercent ?? 0;
  const tooSlow = draft.points.map((p) => p[1]).filter((p) => p > 0 && p < starts);

  const mixed = draft.sourceSensorId === HOTTEST;
  const source = tempSensors.find((s) => s.id === draft.sourceSensorId);
  const srcTemp = mixed ? hottest : (source?.value ?? null);
  const srcName = mixed ? t("CPU ve GPU'dan sıcak olan") : source?.name;

  return (
    <div className={cx("rounded-lg border border-line bg-panel2/50 px-4", locked ? "py-2.5" : "py-4")}>
      <div className="flex items-center gap-2">
        <Fan className="size-3.5 shrink-0 text-accent" />
        <span className="min-w-0 truncate text-[13px] font-medium" title={info?.name || control.name}>{info?.name || control.name}</span>
        <span className="min-w-0 shrink-[20] truncate text-[11px] text-faint">{info?.name ? control.name : control.hardware}</span>
        <Badge tone={control.backend === "uniwill" || control.backend === "clevo" ? "warn" : "dim"}>{control.backend}</Badge>
        {locked && control.mode === "curve" && <Badge tone="accent">{t("Profil yönetiyor")}</Badge>}
        {locked && control.mode === "auto" && <Badge tone="dim">{t("Otomatik")}</Badge>}
        <span className="num ml-auto shrink-0 text-[13px]">
          {fmt(control.rpm, 0, " RPM")} · <span className="text-accent">{fmt(control.percent, 0, "%")}</span>
        </span>
        <button
          type="button"
          aria-expanded={showTools}
          aria-label={t("Fan araçları")}
          title={t("Ad ver, hangi fan olduğunu bul, ölç")}
          disabled={testing}
          onClick={toggleTools}
          className={cx("-mr-1.5 shrink-0 cursor-pointer rounded-md p-1 hover:bg-panel2 hover:text-text disabled:cursor-default", showTools ? "text-accent" : "text-faint")}
        >
          <SlidersHorizontal className="size-3.5" />
        </button>
      </div>
      {showTools && (
        <div className="mt-2 border-t border-line pt-2">
          <FanTools control={control} info={info} test={test} onChanged={onTest} />
        </div>
      )}
      {!locked && (
      <fieldset disabled={testing} className={cx("mt-2 flex min-w-0 flex-col gap-2", testing && "opacity-50")}>
      <div className="flex flex-wrap items-center gap-2">
        <Segmented<FanMode>
          value={mode}
          onChange={(m) => void switchMode(m)}
          options={[
            { value: "auto", label: t("Otomatik") },
            { value: "manual", label: t("Manuel") },
            { value: "curve", label: t("Eğri") },
          ]}
        />
        {mode === "curve" && (
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            className="ml-auto flex min-w-0 cursor-pointer items-center gap-2 rounded-md px-2 py-1 text-xs text-dim hover:bg-panel2 hover:text-text"
          >
            {dirty && <span className="shrink-0 text-warn">{t("Kaydedilmedi")}</span>}
            {!open && !dirty && srcName && (
              <span className="truncate">
                {srcName} <span className="num" style={{ color: tempColor(srcTemp) }}>{fmt(srcTemp, 0, "°C")}</span>
              </span>
            )}
            <span className="shrink-0">{open ? t("Eğriyi gizle") : t("Eğriyi göster")}</span>
            <ChevronDown className={cx("size-3.5 shrink-0 transition-transform duration-150", open && "rotate-180")} />
          </button>
        )}
      </div>

      {mode === "manual" && (
        <div className="flex items-center gap-4">
          <input
            type="range"
            min={0}
            max={100}
            step={1}
            value={manual}
            className="flex-1"
            onChange={(e) => setManual(Number(e.target.value))}
            onPointerUp={() => void call(api.fanSet(control.id, manual)).then(onChanged)}
            onKeyUp={() => void call(api.fanSet(control.id, manual)).then(onChanged)}
          />
          <span className="num w-10 text-right text-sm text-accent">{manual}%</span>
        </div>
      )}

      {mode === "curve" && open && (
        <div className="flex flex-col gap-2">
          {tempSensors.length === 0 && hottest == null ? (
            <Notice>{t("Eğri için kaynak sıcaklık sensörü bulunamadı.")}</Notice>
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-2 text-xs text-dim">
                {t("Kaynak")}
                <Select
                  className="max-w-64 flex-1"
                  value={draft.sourceSensorId}
                  onChange={(v) => upd({ sourceSensorId: v })}
                  options={[{ value: HOTTEST, label: t("CPU ve GPU'dan sıcak olan") }, ...tempSensors.map((s) => ({ value: s.id, label: `${s.hardware} · ${s.name}` }))]}
                />
                <span className="num" style={{ color: tempColor(srcTemp) }}>{fmt(srcTemp, 0, "°C")}</span>
                <span className="ml-auto">{t("Histerezis")}</span>
                <Input
                  type="number"
                  min={0}
                  max={15}
                  className="num w-14"
                  value={draft.hysteresisC}
                  onChange={(e) => upd({ hysteresisC: Math.min(15, Math.max(0, Number(e.target.value) || 0)) })}
                />
                °C
              </div>
              <CurveEditor points={draft.points} onChange={(p) => upd({ points: p })} currentTemp={srcTemp} />
              <div className="flex flex-wrap items-center gap-1.5">
                {draft.points.map((p, i) => (
                  <span key={i} className="inline-flex items-center gap-1 rounded-lg border border-line px-1 py-0.5 text-[11px] text-dim">
                    <input
                      type="number"
                      className="num selectable w-9 bg-transparent text-right text-text outline-none"
                      value={p[0]}
                      onChange={(e) => upd({ points: draft.points.map((q, j) => (j === i ? [Math.min(110, Math.max(0, Number(e.target.value) || 0)), q[1]] : q)) })}
                    />
                    °→
                    <input
                      type="number"
                      className="num selectable w-9 bg-transparent text-right text-text outline-none"
                      value={p[1]}
                      onChange={(e) => upd({ points: draft.points.map((q, j) => (j === i ? [q[0], Math.min(100, Math.max(0, Number(e.target.value) || 0))] : q)) })}
                    />
                    %
                    {draft.points.length > 2 && (
                      <button type="button" className="cursor-pointer text-faint hover:text-hot" onClick={() => upd({ points: draft.points.filter((_, j) => j !== i) })}>
                        <Trash2 className="size-3" />
                      </button>
                    )}
                  </span>
                ))}
                <Btn
                  small
                  variant="ghost"
                  onClick={() => {
                    const last = draft.points[draft.points.length - 1] ?? [50, 50];
                    upd({ points: [...draft.points, [Math.min(100, last[0] + 5), last[1]]] });
                  }}
                >
                  <Plus /> {t("Nokta")}
                </Btn>
                <Btn small variant="primary" className="ml-auto" disabled={!dirty || !draft.sourceSensorId} onClick={() => void saveCurve()}>
                  {curve?.enabled && !dirty ? t("Eğri etkin") : t("Kaydet & uygula")}
                </Btn>
              </div>
              {tooSlow.length > 0 && (
                <div className="text-[11px] text-warn">
                  {t("Bu fan {start}% altında dönmeye başlamıyor; eğride {low}% var. Durursa ancak hızlanınca yeniden döner.", { start: starts, low: Math.min(...tooSlow) })}
                </div>
              )}
              <div className="text-[11px] text-faint">{t("Noktaları sürükleyin · boş alana çift tık: ekle · noktaya çift tık: sil")}</div>
            </>
          )}
        </div>
      )}
      </fieldset>
      )}
    </div>
  );
}

export default function Sensors() {
  const [settings, update] = useSettings();
  const { data: bridge, error, refresh } = usePoll<BridgeState>(() => api.bridgeStatus(), 1500);
  const { data: curves, refresh: refreshCurves } = usePoll<FanCurve[]>(() => api.getFanCurves(), null);
  const latest = useLatest();
  const partTemps = [latest?.cpu.tempC, latest?.gpu?.tempC].filter((v) => v != null);
  const hottest = partTemps.length ? Math.max(...partTemps) : null;
  const { data: fanTest, refresh: refreshTest } = usePoll<FanTestView>(() => api.getFanTest(), 1000);
  const [kind, setKind] = useState("all");
  const [q, setQ] = useState("");

  const status: BridgeStatus = bridge?.status ?? "stopped";
  // Started or stopped, here or in the corner: show it without waiting for the next reading.
  const known = useBridge()?.status;
  useEffect(() => void refresh(), [known, refresh]);
  const sensors = bridge?.sensors ?? [];
  const controls = bridge?.controls ?? [];
  const tempSensors = useMemo(() => sensors.filter((s) => s.kind === "Temperature"), [sensors]);
  const kinds = useMemo(() => [...new Set(sensors.map((s) => s.kind))].sort(), [sensors]);

  const grouped = useMemo(() => {
    const ql = q.trim().toLowerCase();
    const map = new Map<string, Sensor[]>();
    for (const s of sensors) {
      if (kind !== "all" && s.kind !== kind) continue;
      if (ql && !`${s.hardware} ${s.name}`.toLowerCase().includes(ql)) continue;
      const k = s.hardware || t("Diğer");
      if (!map.has(k)) map.set(k, []);
      map.get(k)!.push(s);
    }
    return [...map.entries()];
  }, [sensors, kind, q]);

  const preset: FanPreset = settings?.fanPreset ?? "custom";
  const presetInfo = FAN_PRESETS.find((p) => p.value === preset);
  const setPreset = async (p: FanPreset) => {
    if (p === preset) return;
    patchSettingsLocal({ fanPreset: p });
    const ok = await call(api.setFanPreset(p).then(() => true));
    await reloadSettings();
    if (ok) changed();
  };

  const changed = () => {
    void refresh();
    void refreshCurves();
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Sensörler & Fanlar")}
        sub={t("Anakart ve işlemci sensörleri, fan kontrolü, FPS ölçümü")}
        right={
          <>
            <Badge tone={STATUS[status]?.tone ?? "dim"}>{STATUS[status]?.label ?? status}</Badge>
            {bridge?.status === "running" && <Badge tone={bridge.elevated ? "ok" : "warn"}>{bridge.elevated ? t("Yönetici") : t("Kısıtlı")}</Badge>}
            {bridge?.fpsAvailable && <Badge tone="accent">FPS</Badge>}
            {status === "running" || status === "starting" ? (
              <Btn variant="danger" onClick={stopBridge}>
                <Square /> {t("Durdur")}
              </Btn>
            ) : (
              <StartBridge />
            )}
          </>
        }
      />

      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0">
        {(bridge?.message || error) && <Notice tone={status === "error" || status === "missing" || error ? "hot" : "accent"}>{tb(bridge?.message ?? error ?? "")}</Notice>}
        {bridge?.fanBoost && (
          <Notice tone="warn">
            <div className="flex flex-wrap items-center gap-4">
              <span className="min-w-0 flex-1">
                {t("Fanlar")} <b>{t("tam hız (boost) modunda")}</b>
                {t(": EC her iki fanı sıcaklıktan bağımsız maksimumda tutuyor. Bu mod klavyedeki fan kısayolu (Fn) veya Control Center ile açılır; açıkken fan profilleri etki etmez.")}
              </span>
              <Btn onClick={() => void call(api.fanBoostOff(), t("Tam hız modu kapatıldı"))}>{t("Tam hız modunu kapat")}</Btn>
            </div>
          </Notice>
        )}

        {status !== "running" && (
          <Card bodyClass="flex flex-wrap items-center gap-4">
            <div className="min-w-64 flex-1 text-[13px] leading-relaxed text-dim">
              {t("İşlemci sıcaklığı ve gücü, anakart fanları ve FPS için sensör köprüsü gerekir. Donanıma yönetici izniyle eriştiği için başlatırken Windows onay ister. Köprü kapalıyken de uygulama kullanım, bellek ve ekran kartı bilgilerini gösterir.")}
            </div>
            <div className="w-72">
              <Toggle
                checked={settings?.bridgeElevated ?? true}
                disabled={!settings}
                onChange={(v) => update({ bridgeElevated: v })}
                label={t("Yönetici olarak başlat")}
                hint={t("Kapalıyken yalnızca yetki gerektirmeyen sensörler okunur; fan kontrolü ve FPS çalışmayabilir.")}
              />
              <Toggle checked={settings?.startBridgeOnLaunch ?? false} disabled={!settings} onChange={(v) => update({ startBridgeOnLaunch: v })} label={t("Uygulama açılışında başlat")} />
            </div>
          </Card>
        )}

        {bridge?.ecBackend && (
          <Card title={t("Deneysel: Dizüstü EC fan kontrolü ({backend})", { backend: bridge.ecBackend })} icon={<ShieldAlert />}>
            <Notice tone="warn">
              <b>{t("Uyarı:")}</b>{" "}
              {t("Bu özellik gömülü denetleyiciye (EC) doğrudan yazar ve üretici tarafından desteklenmez. Yanlış fan hızı aşırı ısınmaya, kararsızlığa veya donanım hasarına yol açabilir. Fanları düşük hıza sabitleyip yük altında bırakmayın; sorun olursa bilgisayarı yeniden başlatmak EC'yi fabrika davranışına döndürür. Sorumluluk size aittir.")}
            </Notice>
            <div className="mt-2">
              <Toggle
                checked={settings?.ecFanControl ?? false}
                disabled={!settings}
                onChange={(v) => update({ ecFanControl: v })}
                label={t("EC fan kontrolünü etkinleştir")}
                hint={bridge.ecEnabled ? t("Etkin — dizüstü fanları aşağıda kontrol edilebilir.") : t("Kapalı — EC yalnızca okunur, yazma yapılmaz. Değişiklik köprü yeniden başlatılınca geçerli olabilir.")}
              />
            </div>
          </Card>
        )}

        {bridge?.cpuLimits && <CpuLimitsCard limits={bridge.cpuLimits} />}

        <Card title={t("Fan Kontrolü")} icon={<Fan />} bodyClass="flex flex-col gap-4">
          <div className="rounded-lg border border-accent/25 bg-accent/5 p-4">
            <div className="mb-2 flex flex-wrap items-center gap-4">
              <span className="text-[13px] font-semibold">{t("Fan profili")}</span>
              <Segmented<FanPreset> value={preset} onChange={(p) => void setPreset(p)} options={FAN_PRESETS.map((p) => ({ value: p.value, label: p.label }))} />
              <div className="ml-auto flex items-center gap-2 text-xs text-dim">
                {t("Oyun sırasında fan profili")}
                <Select<FanPreset | "none">
                  className="h-7"
                  disabled={!settings}
                  value={settings?.gameFanPreset ?? "none"}
                  onChange={(v) => update({ gameFanPreset: v })}
                  options={[{ value: "none" as const, label: t("Değiştirme") }, ...FAN_PRESETS.filter((p) => p.value !== "custom").map((p) => ({ value: p.value, label: p.label }))]}
                />
              </div>
            </div>
            <div className="text-xs text-dim">
              {presetInfo?.desc ?? ""}
              {preset !== "custom" && " " + t("Fan başına ayar için \"Özel\" seçin.")}
            </div>
            <NightFanLimit active={bridge?.fanLimit ?? null} />
          </div>

          {controls.length === 0 && (
            <Notice tone="warn">
              {t("Profilin uygulanabilmesi için kontrol edilebilir fan gerekli; şu an hiç fan kontrolü yok. Seçiminiz kaydedilir ve fanlar göründüğünde uygulanır.")}{" "}
              {status !== "running"
                ? t("Önce sensör köprüsünü yönetici olarak başlatın.")
                : bridge?.ecBackend
                  ? bridge.ecEnabled
                    ? t("EC fan kontrolü açık ama fanlar listelenmedi; yukarıdaki sensör köprüsü mesajına bakın.")
                    : t("Bu dizüstünde fanlar EC üzerinden yönetiliyor: yukarıdaki deneysel \"EC fan kontrolünü etkinleştir\" seçeneğini açın.")
                  : t("Masaüstü anakartlarda SuperIO desteği ve PawnIO sürücüsü gerekir; dizüstülerde Uniwill/Tongfang ve Clevo kasaları desteklenir (Clevo için üreticinin Control Center sürücüsü kurulu olmalı).")}
            </Notice>
          )}

          {controls.length > 0 && (
            <div className="grid grid-cols-1 items-start gap-4 xl:grid-cols-2">
              {controls.map((c) => (
                <FanCard key={c.id} control={c} curve={curves?.find((x) => x.controlId === c.id)} tempSensors={tempSensors} hottest={hottest} info={settings?.fanInfo[c.id]} test={fanTest} onTest={() => void refreshTest()} onChanged={changed} locked={preset !== "custom"} />
              ))}
            </div>
          )}
        </Card>

        <Card
          title={t("Sensörler ({count})", { count: sensors.length })}
          icon={<Thermometer />}
          bodyClass="p-0"
          right={
            <>
              <Input placeholder={t("Ara…")} value={q} onChange={(e) => setQ(e.target.value)} className="h-7 w-36" />
              <Select className="h-7" value={kind} onChange={setKind} options={[{ value: "all", label: t("Tüm türler") }, ...kinds.map((k) => ({ value: k, label: k }))]} />
            </>
          }
        >
          {grouped.length ? (
            grouped.map(([hwName, list]) => (
              <div key={hwName}>
                <div className="flex items-center gap-2 border-b border-line bg-panel2/60 px-4 py-2 text-xs font-medium">
                  {hwName} <span className="text-faint">{list[0]?.hardwareType}</span>
                </div>
                <table className="w-full text-[13px]">
                  <tbody>
                    {list.map((s) => {
                      const u = sensorUnit(s.kind);
                      const d = sensorDigits(s.kind);
                      return (
                        <tr key={s.id} className="border-b border-line/50 last:border-0 hover:bg-panel2/40">
                          <td className="max-w-0 w-full truncate px-4 py-2">{s.name}</td>
                          <td className="px-2 text-[11px] text-faint">{s.kind}</td>
                          <td className="num w-24 px-2 text-right" style={{ color: s.kind === "Temperature" ? tempColor(s.value) : undefined }}>
                            {fmt(s.value, d)} <span className="text-faint">{u}</span>
                          </td>
                          <td className="num w-20 px-2 text-right text-faint">{fmt(s.min, d)}</td>
                          <td className="num w-20 px-4 text-right text-faint">{fmt(s.max, d)}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            ))
          ) : (
            <Empty>{sensors.length ? t("Filtreyle eşleşen sensör yok") : status === "running" ? t("Henüz sensör verisi yok.") : t("Sensör köprüsü kapalı, bu yüzden sensör verisi yok.")}</Empty>
          )}
        </Card>
      </div>
    </div>
  );
}
