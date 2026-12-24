import { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api, errText } from "../lib/api";
import { call, toast } from "../lib/store";
import { fmtTime } from "../lib/format";
import type { BackupPreview, BackupSection } from "../lib/types";
import { Btn } from "./ui";
import { Group, Row, SwitchRow } from "./SettingsRows";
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

  if (file)
    return (
      <Group title={t("Ayar yedeği")}>
        <Row label={t("{time} tarihli yedek (sürüm {version}, {cpu}). Hangileri gelsin?", { time: fmtTime(file.info.createdAt), version: file.info.version, cpu: file.info.cpu })} />
        {ALL.map((s) => (
          <SwitchRow key={s} checked={parts.includes(s)} onChange={(v) => setParts(v ? [...parts, s] : parts.filter((p) => p !== s))} {...describe(s, file.info)} />
        ))}
        <div className="flex justify-end gap-2 px-4 py-3">
          <Btn variant="ghost" disabled={busy} onClick={() => setFile(null)}>
            {t("Vazgeç")}
          </Btn>
          <Btn variant="primary" disabled={busy || !parts.length} onClick={() => void restore(file.path, parts, false)}>
            {t("Geri yükle")}
          </Btn>
        </div>
      </Group>
    );

  return (
    <Group title={t("Ayar yedeği")} note={t("Dosya şifreli değildir: makro metinlerini ve kural koyduğunuz uygulamaların yollarını da içerir. Windows ile başlatma, yönetici köprüsü ve deneysel fan kontrolü yedekten gelmez.")}>
      <Row label={t("Ayarları dosyaya kaydet")} hint={t("Fan eğrileri, aydınlatma, makrolar, ağ kuralları ve diğer ayarlar tek dosyada toplanır.")}>
        <Btn small onClick={() => void store()}>
          {t("Yedek al")}
        </Btn>
      </Row>
      <Row label={t("Dosyadan geri yükle")} hint={t("Başka bir bilgisayara taşımak ya da Windows'u yeniden kurduktan sonra geri almak için. Hangi ayarların geleceğini siz seçersiniz.")}>
        <Btn small onClick={() => void pick()}>
          {t("Yedek seç")}
        </Btn>
      </Row>
      {undo && (
        <Row label={t("Ayarlar geri yüklendi")} hint={t("Listeye eklenen oyunlar kalır")}>
          <Btn small disabled={busy} onClick={() => void restore(undo.path, undo.parts, true)}>
            {t("Geri yüklemeyi geri al")}
          </Btn>
        </Row>
      )}
    </Group>
  );
}
