import { useEffect, useState } from "react";
import { Camera, Check, FileSearch, FileUp, FolderOpen, FolderUp, Layers, Plus, RotateCcw, Save, ScanSearch, Trash2, X } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errText } from "../lib/api";
import { call, toast, usePoll } from "../lib/store";
import { fmtMb, fmtTime } from "../lib/format";
import type { ActivationReport, ConfigBackup, Game, LogFinding, Profile, ProfileList } from "../lib/types";
import { Badge, Btn, Card, Empty, Input, Modal, Notice, PageHeader, Select } from "../components/ui";
import { t, tb } from "../lib/i18n";

const PRESETS = [
  { name: "Path Tracing + Görsel Modlar", description: "Görsel kalite odaklı mod seti" },
  { name: "Performans / Rekabetçi", description: "Düşük gecikme, yüksek FPS" },
];

function ImportModal({ gameId, profile, onClose, onDone }: { gameId: string; profile: Profile; onClose: () => void; onDone: () => void }) {
  const [src, setSrc] = useState("");
  const [rel, setRel] = useState("");
  const [busy, setBusy] = useState(false);
  const pick = async (directory: boolean) => {
    try {
      const p = await open({ multiple: false, directory });
      if (p && !Array.isArray(p)) setSrc(p);
    } catch (e) {
      toast(errText(e), "error");
    }
  };
  return (
    <Modal title={t("İçe aktar → {name}", { name: profile.name })} onClose={onClose}>
      <div className="flex flex-col gap-4 text-[13px]">
        <div>
          <div className="mb-1 text-dim">{t("Kaynak dosya veya klasör")}</div>
          <div className="flex gap-1.5">
            <Input className="flex-1" value={src} onChange={(e) => setSrc(e.target.value)} placeholder="C:\Mods\..." />
            <Btn onClick={() => void pick(false)}>
              <FileUp /> {t("Dosya")}
            </Btn>
            <Btn onClick={() => void pick(true)}>
              <FolderUp /> {t("Klasör")}
            </Btn>
          </div>
        </div>
        <div>
          <div className="mb-1 text-dim">{t("Oyun klasörüne göre hedef yol")}</div>
          <Input className="w-full" value={rel} onChange={(e) => setRel(e.target.value)} placeholder={t("ör. archive\\pc\\mod  (boş = oyun kökü)")} />
          <div className="mt-1 text-[11px] leading-snug text-faint">
            {t("Klasör seçildiğinde içeriği bu hedefin altına kopyalanır. Profil etkinleştirildiğinde dosyalar oyun klasörüne link (junction/hardlink) olarak bağlanır.")}
          </div>
        </div>
        <div className="flex justify-end gap-2">
          <Btn onClick={onClose}>{t("Vazgeç")}</Btn>
          <Btn
            variant="primary"
            disabled={!src || busy}
            onClick={async () => {
              setBusy(true);
              const n = await call(api.importIntoProfile(gameId, profile.id, src, rel.trim()));
              setBusy(false);
              if (n !== undefined) {
                toast(t("{n} dosya içe aktarıldı", { n }), "ok");
                onDone();
                onClose();
              }
            }}
          >
            {busy ? t("Kopyalanıyor…") : t("İçe aktar")}
          </Btn>
        </div>
      </div>
    </Modal>
  );
}

function ConfigSection({ gameId }: { gameId: string }) {
  const paths = usePoll<string[]>(() => api.getConfigPaths(gameId), null, [gameId]);
  const backups = usePoll<ConfigBackup[]>(() => api.listConfigBackups(gameId), null, [gameId]);
  const [suggest, setSuggest] = useState<string[]>([]);
  const [input, setInput] = useState("");
  const [label, setLabel] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setSuggest([]);
  }, [gameId]);

  const list = paths.data ?? [];
  const setPaths = async (next: string[]) => {
    paths.setData(next);
    await call(api.setConfigPaths(gameId, next));
    void paths.refresh();
  };
  const add = (p: string) => {
    const v = p.trim();
    if (!v || list.includes(v)) return;
    void setPaths([...list, v]);
    setInput("");
    setSuggest((s) => s.filter((x) => x !== v));
  };
  const pick = async (directory: boolean) => {
    try {
      const p = await open({ multiple: false, directory });
      if (p && !Array.isArray(p)) add(p);
    } catch (e) {
      toast(errText(e), "error");
    }
  };

  return (
    <Card title={t("Config Yedekleri (.ini / .json / .xml)")} icon={<Save />} bodyClass="flex flex-col gap-4">
      <div>
        <div className="mb-1 flex items-center gap-2 text-xs text-dim">
          {t("İzlenen yollar")}
          <Btn
            small
            variant="ghost"
            className="ml-auto"
            onClick={async () => {
              const s = await call(api.suggestConfigPaths(gameId));
              if (s) {
                const fresh = s.filter((x) => !list.includes(x));
                setSuggest(fresh);
                if (!fresh.length) toast(t("Yeni öneri bulunamadı"));
              }
            }}
          >
            <ScanSearch /> {t("Öner")}
          </Btn>
        </div>
        {list.length ? (
          list.map((p) => (
            <div key={p} className="flex items-center gap-2 border-b border-line/50 py-2 text-xs last:border-0">
              <span className="selectable num min-w-0 flex-1 truncate" title={p}>
                {p}
              </span>
              <button type="button" className="cursor-pointer text-faint hover:text-hot" onClick={() => void setPaths(list.filter((x) => x !== p))}>
                <X className="size-3.5" />
              </button>
            </div>
          ))
        ) : (
          <div className="py-2 text-xs text-faint">{t("Henüz yol eklenmedi.")}</div>
        )}
        {suggest.length > 0 && (
          <div className="mt-1.5 flex flex-col gap-1">
            {suggest.slice(0, 12).map((p) => (
              <button key={p} type="button" onClick={() => add(p)} className="num cursor-pointer truncate rounded-lg border border-dashed border-line2 px-1.5 py-0.5 text-left text-[11px] text-faint hover:border-accent/50 hover:text-accent" title={p}>
                + {p}
              </button>
            ))}
          </div>
        )}
        <div className="mt-2 flex gap-1.5">
          <Input className="flex-1" value={input} onChange={(e) => setInput(e.target.value)} onKeyDown={(e) => e.key === "Enter" && add(input)} placeholder={t("Dosya veya klasör yolu")} />
          <Btn onClick={() => add(input)}>
            <Plus />
          </Btn>
          <Btn onClick={() => void pick(false)} title={t("Dosya seç")}>
            <FileUp />
          </Btn>
          <Btn onClick={() => void pick(true)} title={t("Klasör seç")}>
            <FolderUp />
          </Btn>
        </div>
      </div>

      <div className="flex gap-1.5">
        <Input className="flex-1" value={label} onChange={(e) => setLabel(e.target.value)} placeholder={t("Yedek etiketi (ör. yama öncesi)")} />
        <Btn
          variant="primary"
          disabled={!list.length || busy}
          onClick={async () => {
            setBusy(true);
            const b = await call(api.backupConfigs(gameId, label.trim() || t("Yedek")));
            setBusy(false);
            if (b) {
              toast(t("{n} dosya yedeklendi", { n: b.fileCount }), "ok");
              setLabel("");
              void backups.refresh();
            }
          }}
        >
          <Save /> {t("Yedekle")}
        </Btn>
      </div>

      <div>
        {backups.data?.length ? (
          backups.data.map((b) => (
            <div key={b.id} className="flex items-center gap-2 border-b border-line/50 py-2 text-[13px] last:border-0">
              <div className="min-w-0 flex-1">
                <div className="truncate">{b.label}</div>
                <div className="num text-[11px] text-faint">
                  {fmtTime(b.createdAt)} · {t("{n} dosya", { n: b.fileCount })} · {b.sizeKb.toFixed(0)} KB
                </div>
              </div>
              <Btn
                small
                onClick={async () => {
                  if (!window.confirm(t("“{label}” yedeği geri yüklensin mi? Mevcut config dosyalarının üzerine yazılır.", { label: b.label }))) return;
                  const n = await call(api.restoreConfigBackup(gameId, b.id));
                  if (n !== undefined) toast(t("{n} dosya geri yüklendi", { n }), "ok");
                }}
              >
                <RotateCcw /> {t("Geri yükle")}
              </Btn>
              <Btn
                small
                variant="ghost"
                onClick={async () => {
                  if (!window.confirm(t("Yedek silinsin mi?"))) return;
                  await call(api.deleteConfigBackup(gameId, b.id));
                  void backups.refresh();
                }}
              >
                <Trash2 />
              </Btn>
            </div>
          ))
        ) : (
          <div className="text-xs text-faint">{backups.error ? tb(backups.error) : t("Henüz yedek yok.")}</div>
        )}
      </div>
    </Card>
  );
}

function LogSection({ gameId }: { gameId: string }) {
  const [findings, setFindings] = useState<LogFinding[] | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setFindings(null), [gameId]);
  const sev = { error: "hot", warning: "warn", info: "dim" } as const;
  const sevLabel = { error: t("Hata"), warning: t("Uyarı"), info: t("Bilgi") } as const;
  return (
    <Card
      title={t("Mod Log Analizi")}
      icon={<FileSearch />}
      bodyClass="flex flex-col gap-2"
      right={
        <Btn
          small
          variant="primary"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            const f = await call(api.analyzeLogs(gameId));
            setBusy(false);
            if (f) setFindings(f);
          }}
        >
          <FileSearch /> {busy ? t("Analiz ediliyor…") : t("Logları analiz et")}
        </Btn>
      }
    >
      {findings === null ? (
        <div className="text-xs text-dim">{t("red4ext, BepInEx, MelonLoader, Cyber Engine Tweaks, redscript ve çökme loglarını tarar; eksik bağımlılık ve çakışmaları okunabilir biçimde listeler.")}</div>
      ) : findings.length === 0 ? (
        <Notice tone="accent">
          <Check className="mr-1 inline size-3.5" />
          {t("Sorun bulunamadı (veya bu oyunda bilinen bir mod logu yok).")}
        </Notice>
      ) : (
        findings.map((f, i) => (
          <div key={i} className={`rounded-lg border-l-2 bg-panel2/50 px-4 py-2 ${f.severity === "error" ? "border-hot" : f.severity === "warning" ? "border-warn" : "border-line2"}`}>
            <div className="flex items-center gap-2">
              <Badge tone={sev[f.severity] ?? "dim"}>{sevLabel[f.severity] ?? f.severity}</Badge>
              <span className="truncate text-[13px] font-medium">{tb(f.title)}</span>
              <span className="num ml-auto shrink-0 truncate text-[11px] text-faint" title={f.file}>
                {f.file.split(/[\\/]/).slice(-2).join("\\")}:{f.lineNo}
              </span>
            </div>
            <div className="mt-1 text-xs leading-snug text-dim">{tb(f.detail)}</div>
            {f.line && <div className="selectable num mt-1 truncate text-[11px] text-faint" title={f.line}>{f.line}</div>}
          </div>
        ))
      )}
    </Card>
  );
}

export default function Profiles() {
  const games = usePoll<Game[]>(() => api.listGames(), null);
  const [gameId, setGameId] = useState<string>("");
  const [name, setName] = useState("");
  const [desc, setDesc] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [report, setReport] = useState<ActivationReport | null>(null);
  const [changed, setChanged] = useState<string[] | null>(null);
  const [importFor, setImportFor] = useState<Profile | null>(null);

  useEffect(() => {
    if (!gameId && games.data?.length) setGameId(games.data[0].id);
  }, [games.data, gameId]);

  const profiles = usePoll<ProfileList>(() => (gameId ? api.listProfiles(gameId) : Promise.resolve({ profiles: [], activeId: null, hasSnapshot: false })), null, [gameId]);
  useEffect(() => {
    setReport(null);
    setChanged(null);
  }, [gameId]);

  const game = games.data?.find((g) => g.id === gameId);
  const pl = profiles.data;
  const activeId = pl?.activeId ?? null;

  const activate = async (id: string | null, label: string) => {
    if (game?.running && !window.confirm(t("Oyun şu anda çalışıyor. Profil değiştirmek dosyaları kilitleyebilir veya bozabilir. Yine de devam edilsin mi?"))) return;
    setBusy(id ?? "vanilla");
    const r = await call(api.activateProfile(gameId, id));
    setBusy(null);
    if (r) {
      setReport(r);
      toast(t("“{label}” etkin", { label }), "ok");
    }
    void profiles.refresh();
  };

  const create = async (n: string, d: string) => {
    if (!n.trim()) return;
    const p = await call(api.createProfile(gameId, n.trim(), d.trim()));
    if (p) {
      setName("");
      setDesc("");
      void profiles.refresh();
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t("Mod Profilleri")}
        sub={t("Modlu ve modsuz oyun arasında tek tıkla geçiş, ayar dosyası yedekleri ve mod hatalarını bulma")}
        right={
          <Select
            className="w-72"
            value={gameId}
            onChange={setGameId}
            options={games.data?.length ? games.data.map((g) => ({ value: g.id, label: g.name })) : [{ value: "", label: t("Oyun bulunamadı") }]}
          />
        }
      />
      {!game ? (
        <Empty>{games.error ? tb(games.error) : t("Önce Oyunlar sayfasından kütüphaneyi tarayın veya bir oyun ekleyin.")}</Empty>
      ) : (
        <div className="grid min-h-0 flex-1 grid-cols-12 gap-4">
          <div className="col-span-12 flex min-h-0 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0 lg:col-span-7">
            <Card
              title={t("Profiller")}
              icon={<Layers />}
              bodyClass="flex flex-col gap-2"
              right={
                <>
                  <Badge tone={pl?.hasSnapshot ? "ok" : "dim"}>{pl?.hasSnapshot ? t("Vanilla anlık görüntüsü var") : t("Anlık görüntü yok")}</Badge>
                  <Btn
                    small
                    title={t("Oyun klasörünün mevcut (modsuz) halinin dosya listesini kaydeder")}
                    disabled={busy !== null}
                    onClick={async () => {
                      if (pl?.hasSnapshot && !window.confirm(t("Mevcut anlık görüntünün üzerine yazılsın mı? Oyun klasörü şu an modsuz (vanilla) olmalı."))) return;
                      setBusy("snapshot");
                      const n = await call(api.takeSnapshot(gameId));
                      setBusy(null);
                      if (n !== undefined) toast(t("Anlık görüntü alındı: {n} dosya", { n }), "ok");
                      void profiles.refresh();
                    }}
                  >
                    <Camera /> {busy === "snapshot" ? t("Alınıyor…") : t("Vanilla anlık görüntüsü al")}
                  </Btn>
                </>
              }
            >
              <div className="selectable truncate text-[11px] text-faint" title={game.installDir}>
                {game.installDir}
              </div>

              {/* built-in vanilla row */}
              <div className={`flex items-center gap-2 rounded-lg border px-4 py-2 ${activeId === null ? "border-accent/50 bg-accent/5" : "border-line"}`}>
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2 text-[13px] font-medium">
                    {t("Vanilla / Saf")} {activeId === null && <Badge tone="accent">{t("Etkin")}</Badge>}
                  </div>
                  <div className="text-[11px] text-faint">{t("Hiçbir profil bağlı değil; oyun klasörü orijinal haliyle.")}</div>
                </div>
                <Btn small variant="primary" disabled={activeId === null || busy !== null} onClick={() => void activate(null, "Vanilla")}>
                  {busy === "vanilla" ? t("Geçiliyor…") : t("Etkinleştir")}
                </Btn>
              </div>

              {pl?.profiles.map((p) => (
                <div key={p.id} className={`rounded-lg border px-4 py-2 ${activeId === p.id ? "border-accent/50 bg-accent/5" : "border-line"}`}>
                  <div className="flex items-center gap-2">
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2 text-[13px] font-medium">
                        <span className="truncate">{p.name}</span>
                        {activeId === p.id && <Badge tone="accent">{t("Etkin")}</Badge>}
                      </div>
                      <div className="truncate text-[11px] text-faint">
                        {p.description || t("Açıklama yok")} · <span className="num">{t("{n} dosya", { n: p.fileCount })} · {fmtMb(p.sizeMb)} · {fmtTime(p.createdAt)}</span>
                      </div>
                    </div>
                    <Btn small variant="primary" disabled={activeId === p.id || busy !== null} onClick={() => void activate(p.id, p.name)}>
                      {busy === p.id ? t("Geçiliyor…") : t("Etkinleştir")}
                    </Btn>
                  </div>
                  <div className="mt-2 flex flex-wrap gap-1.5">
                    <Btn small onClick={() => void call(api.openProfileFolder(gameId, p.id))}>
                      <FolderOpen /> {t("Klasörü aç")}
                    </Btn>
                    <Btn small onClick={() => setImportFor(p)}>
                      <FileUp /> {t("İçe aktar")}
                    </Btn>
                    <Btn
                      small
                      disabled={!pl.hasSnapshot || busy !== null}
                      title={pl.hasSnapshot ? t("Anlık görüntüden sonra eklenen dosyaları bu profile taşır") : t("Önce vanilla anlık görüntüsü alın")}
                      onClick={async () => {
                        if (!window.confirm(t("Oyun klasöründe anlık görüntüden sonra eklenen dosyalar “{name}” profiline taşınacak. Devam edilsin mi?", { name: p.name }))) return;
                        setBusy("capture");
                        const r = await call(api.captureChanges(gameId, p.id));
                        setBusy(null);
                        if (r) {
                          toast(t("{n} dosya profile taşındı", { n: r.moved }), "ok");
                          setChanged(r.changed);
                        }
                        void profiles.refresh();
                      }}
                    >
                      <ScanSearch /> {t("Değişiklikleri yakala")}
                    </Btn>
                    <Btn
                      small
                      variant="danger"
                      className="ml-auto"
                      disabled={activeId === p.id}
                      title={activeId === p.id ? t("Etkin profil silinemez") : undefined}
                      onClick={async () => {
                        if (!window.confirm(t("“{name}” profili ve içindeki dosyalar silinsin mi?", { name: p.name }))) return;
                        await call(api.deleteProfile(gameId, p.id));
                        void profiles.refresh();
                      }}
                    >
                      <Trash2 /> {t("Sil")}
                    </Btn>
                  </div>
                </div>
              ))}
              {profiles.error && <Notice tone="hot">{tb(profiles.error)}</Notice>}

              <div className="mt-1 border-t border-line pt-2">
                <div className="flex gap-1.5">
                  <Input className="w-48" placeholder={t("Yeni profil adı")} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && void create(name, desc)} />
                  <Input className="flex-1" placeholder={t("Açıklama (isteğe bağlı)")} value={desc} onChange={(e) => setDesc(e.target.value)} onKeyDown={(e) => e.key === "Enter" && void create(name, desc)} />
                  <Btn variant="primary" disabled={!name.trim()} onClick={() => void create(name, desc)}>
                    <Plus /> {t("Oluştur")}
                  </Btn>
                </div>
                <div className="mt-1.5 flex flex-wrap gap-1">
                  {PRESETS.filter((x) => !pl?.profiles.some((p) => p.name === x.name)).map((x) => (
                    <button key={x.name} type="button" onClick={() => void create(x.name, x.description)} className="cursor-pointer rounded-lg border border-dashed border-line2 px-1.5 py-0.5 text-[11px] text-faint hover:border-accent/50 hover:text-accent">
                      + {x.name}
                    </button>
                  ))}
                </div>
              </div>
            </Card>

            {report && (
              <Card title={t("Son Geçiş Raporu")} right={<Btn small variant="ghost" onClick={() => setReport(null)}><X /></Btn>}>
                <div className="num grid grid-cols-5 gap-2 text-center text-[13px]">
                  {(
                    [
                      [t("Klasör linki"), report.linkedDirs],
                      [t("Dosya linki"), report.linkedFiles],
                      [t("Kopyalanan"), report.copiedFiles],
                      [t("Yedeklenen"), report.backedUp],
                      [t("Geri yüklenen"), report.restored],
                    ] as const
                  ).map(([k, v]) => (
                    <div key={k} className="rounded-lg border border-line py-2">
                      <div className="text-base text-accent">{v}</div>
                      <div className="font-sans text-[11px] text-dim">{k}</div>
                    </div>
                  ))}
                </div>
                {report.warnings.length > 0 && (
                  <div className="mt-2 flex flex-col gap-1">
                    {report.warnings.map((w, i) => (
                      <Notice key={i} tone="warn">
                        <span className="selectable">{tb(w)}</span>
                      </Notice>
                    ))}
                  </div>
                )}
              </Card>
            )}

            {changed && changed.length > 0 && (
              <Card title={t("Değişmiş orijinal dosyalar ({n})", { n: changed.length })} right={<Btn small variant="ghost" onClick={() => setChanged(null)}><X /></Btn>}>
                <Notice tone="warn">{t("Bu dosyalar vanilla anlık görüntüsünden farklı ama orijinalleri elde olmadığından yerinde bırakıldı. Gerekirse mağaza istemcisinden dosya doğrulaması yapın.")}</Notice>
                <div className="selectable num mt-2 max-h-40 overflow-auto text-[11px] leading-relaxed text-dim">
                  {changed.map((c) => (
                    <div key={c} className="truncate">{c}</div>
                  ))}
                </div>
              </Card>
            )}
          </div>

          <div className="col-span-12 flex min-h-0 flex-col gap-4 overflow-auto pr-1 [&>*]:shrink-0 lg:col-span-5">
            <LogSection gameId={gameId} />
            <ConfigSection gameId={gameId} />
          </div>
        </div>
      )}
      {importFor && <ImportModal gameId={gameId} profile={importFor} onClose={() => setImportFor(null)} onDone={() => void profiles.refresh()} />}
    </div>
  );
}
