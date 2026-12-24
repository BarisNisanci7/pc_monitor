import { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Archive } from "lucide-react";
import { api, errText } from "../lib/api";
import { call, toast } from "../lib/store";
import { fmtTime } from "../lib/format";
import type { BackupPreview, BackupSection } from "../lib/types";
import { Btn, Card, Toggle } from "./ui";
import { t, tb } from "../lib/i18n";

const ALL: BackupSection[] = ["general", "fans", "lights", "keys", "network", "display", "games"];

function describe(s: BackupSection, b: BackupPreview): { label: string; hint: string } {
  switch (s) {
    case "general":
      return { label: t("Genel ayarlar"), hint: t("Oyun modu, uyarılar, kısayollar ve dil.") };
    case "fans":
      return {
        label: t("Fan profili ve eğrileri ({n})", { n: b.fanCurves }),
        hint: b.sameMachine ? t("Şimdiki eğrilerin yerine geçer. Soğutma koruması, gece sınırı ve fan adları da gelir.") : t("Yedek başka bir bilgisayardan. Fanların adı ve sınırı farklı olabilir, bu yüzden kapalı geldi."),
      };
    case "lights":
      return { label: t("Aydınlatma"), hint: t("Renkler ve ışıkların kapanma saatleri.") };
    case "keys":
      return { label: t("Tuş atamaları ve makrolar ({n})", { n: b.macros }), hint: t("Şimdikilerin yerine geçer.") };
    case "network":
      return { label: t("Ağ kuralları ({n})", { n: b.netRules }), hint: t("Uygulama sınırları ve engelleri. Şimdikilerin yerine geçer.") };
    case "display":
      return { label: t("Oyun içi gösterge ve panel"), hint: t("Ekran renk modu da buna dahildir.") };
    case "games":
      return { label: t("Elle eklenen oyunlar ({n})", { n: b.games }), hint: t("Listeye eklenir; bu bilgisayarda bulunmayanlar atlanır. Oyunlara özel fan ve ışıklar da gelir.") };
  }
}

const filters = () => [{ name: t("PC Monitor yedeği"), extensions: ["json"] }];

/** Saves every setting to one file and takes chosen parts back from it. */
export function BackupCard() {
  const [file, setFile] = useState<{ path: string; info: BackupPreview } | null>(null);
  const [parts, setParts] = useState<BackupSection[]>([]);
  const [undo, setUndo] = useState<{ path: string; parts: BackupSection[] } | null>(null);
  const [busy, setBusy] = useState(false);

  const store = async () => {
    try {
      const day = new Date().toLocaleDateString("sv-SE"); // YYYY-MM-DD, local
      const path = await save({ defaultPath: `pc-monitor-backup-${day}.json`, filters: filters() });
      if (path) await call(api.saveBackup(path), t("Yedek kaydedildi"));
    } catch (e) {
      toast(errText(e), "error");
    }
  };

  const pick = async () => {
    try {
      const path = await open({ multiple: false, directory: false, filters: filters() });
      if (!path || Array.isArray(path)) return;
      const info = await api.readBackup(path);
      setFile({ path, info });
      setParts(ALL.filter((s) => s !== "fans" || info.sameMachine));
    } catch (e) {
      toast(errText(e), "error");
    }
  };

  const restore = async (path: string, chosen: BackupSection[], undoing: boolean) => {
    setBusy(true);
    const r = await call(api.restoreBackup(path, chosen), undoing ? t("Önceki ayarlara dönüldü") : t("Ayarlar geri yüklendi"));
    setBusy(false);
    if (!r) return;
    if (r.warning) toast(tb(r.warning), "error");
    setFile(null);
    setUndo(undoing ? null : { path: r.undo, parts: chosen });
  };

  return (
    <Card title={t("Ayar yedeği")} icon={<Archive />} className="col-span-12 lg:col-span-6">
      {file ? (
        <>
          <p className="text-[13px] text-dim">
            {t("{time} tarihli yedek (sürüm {version}, {cpu}). Hangileri gelsin?", { time: fmtTime(file.info.createdAt), version: file.info.version, cpu: file.info.cpu })}
          </p>
          {ALL.map((s) => (
            <Toggle key={s} checked={parts.includes(s)} onChange={(v) => setParts(v ? [...parts, s] : parts.filter((p) => p !== s))} {...describe(s, file.info)} />
          ))}
          <div className="mt-2 flex gap-2">
            <Btn small variant="primary" disabled={busy || !parts.length} onClick={() => void restore(file.path, parts, false)}>
              {t("Geri yükle")}
            </Btn>
            <Btn small variant="ghost" disabled={busy} onClick={() => setFile(null)}>
              {t("Vazgeç")}
            </Btn>
          </div>
        </>
      ) : (
        <>
          <p className="text-[13px] leading-relaxed text-dim">
            {t("Fan eğrileri, aydınlatma, makrolar, ağ kuralları ve diğer ayarlar tek dosyaya kaydedilir. Başka bilgisayara taşımak ya da Windows'u yeniden kurduktan sonra geri yüklemek için kullanın.")}
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            <Btn small onClick={() => void store()}>
              {t("Yedek al")}
            </Btn>
            <Btn small onClick={() => void pick()}>
              {t("Yedekten geri yükle")}
            </Btn>
            {undo && (
              <Btn small variant="ghost" disabled={busy} title={t("Listeye eklenen oyunlar kalır")} onClick={() => void restore(undo.path, undo.parts, true)}>
                {t("Geri yüklemeyi geri al")}
              </Btn>
            )}
          </div>
          <p className="mt-3 text-xs leading-snug text-dim">
            {t("Dosya şifreli değildir: makro metinlerini ve kural koyduğunuz uygulamaların yollarını da içerir. Windows ile başlatma, yönetici köprüsü ve deneysel fan kontrolü yedekten gelmez.")}
          </p>
        </>
      )}
    </Card>
  );
}
