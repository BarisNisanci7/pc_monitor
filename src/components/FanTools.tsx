import { useEffect, useState } from "react";
import { Gauge, Search, Square } from "lucide-react";
import { api } from "../lib/api";
import { fmt } from "../lib/format";
import { t, tb } from "../lib/i18n";
import { call, useSettings } from "../lib/store";
import type { FanControl, FanInfo, FanOutcome, FanPhase, FanTestView } from "../lib/types";
import { Btn, Input, Notice, cx } from "./ui";

const PHASE: Record<FanPhase, string> = {
  find: t("Dinleyin ve bakın: hızı değişen fan bu."),
  top: t("Tam hızda dönüyor, en yüksek devir ölçülüyor."),
  stop: t("Durması bekleniyor."),
  climb: t("Dönmeye başladığı hız aranıyor."),
  kick: t("Yeniden döndürülüyor."),
};

/** Endings that need a word; the others speak for themselves. */
const ENDED: Partial<Record<FanOutcome, string>> = {
  noSpin: t("Tam hızda da dönmedi. Bu girişe fan bağlı değil ya da fan devrini bildirmiyor."),
  noControl: t("Fan hız ayarına uymuyor, ayar düşünce yavaşlamadı. BIOS'ta bu girişin DC/PWM ayarı fana uygun olmayabilir."),
  noRestart: t("Fan durdu ve tam hızda bile yeniden dönmedi. Kablosunu ve bir şeye takılıp takılmadığını hemen kontrol edin."),
  hot: t("Sıcaklık yükseldiği için bırakıldı. Bilgisayar boştayken yeniden deneyin."),
  lost: t("Fana ulaşılamadı, deneme yarıda kaldı."),
};

export const hasMessage = (o: FanOutcome) => ENDED[o] != null;

/** Which fan is this, what is it called, and how slow and fast can it go. */
export function FanTools({ control, info, test, onChanged }: { control: FanControl; info: FanInfo | undefined; test: FanTestView | null; onChanged: () => void }) {
  const [settings, update] = useSettings();
  const [name, setName] = useState(info?.name ?? "");
  const [asking, setAsking] = useState(false);
  useEffect(() => setName(info?.name ?? ""), [info?.name]);

  const running = test?.running?.id === control.id ? test.running : null;
  const outcome = test?.ended?.id === control.id ? test.ended.outcome : null;
  const busy = test?.running != null;
  const pump = /pump|pompa/i.test(`${control.name} ${info?.name ?? ""}`);
  const blocked = pump
    ? tb("Pompa ölçülmez: durması işlemciyi hızla ısıtır")
    : control.backend === "uniwill" || control.backend === "clevo"
      ? tb("Dizüstü fanları ölçülmez: durmaları işlemciyi hızla ısıtır")
      : control.rpm == null
        ? tb("Bu fan devrini bildirmiyor, ölçülemez")
        : null;

  const saveName = () => {
    const v = name.trim();
    setName(v);
    if (!settings || v === (info?.name ?? "")) return;
    update({ fanInfo: { ...settings.fanInfo, [control.id]: { startPercent: null, maxRpm: null, ...info, name: v } } });
  };
  const start = (kind: "find" | "measure") => {
    setAsking(false);
    void call(api.startFanTest(control.id, kind)).then(onChanged);
  };

  if (running)
    return (
      <div className="flex flex-wrap items-center gap-3 text-xs text-dim">
        <span className="size-2 animate-pulse rounded-full bg-accent" />
        <span className="min-w-0 flex-1">
          {PHASE[running.phase]} <span className="num text-text">{fmt(running.percent, 0, "%")} · {fmt(running.rpm, 0, " RPM")}</span>
        </span>
        <Btn small onClick={() => void call(api.stopFanTest()).then(onChanged)}>
          <Square /> {t("Durdur")}
        </Btn>
      </div>
    );

  return (
    <div className="flex flex-col gap-2 text-xs text-dim">
      <div className="flex flex-wrap items-center gap-2">
        <Input
          className="h-7 w-44"
          maxLength={40}
          aria-label={t("Fan adı")}
          placeholder={t("Ad verin (ör. Ön fan)")}
          value={name}
          onChange={(e) => setName(e.target.value)}
          onBlur={saveName}
          onKeyDown={(e) => e.key === "Enter" && saveName()}
        />
        <Btn small disabled={busy} title={t("Fanı 8 saniye hızlandırır; zaten hızlıysa yavaşlatır.")} onClick={() => start("find")}>
          <Search /> {t("Hangi fan?")}
        </Btn>
        {!blocked && (
          <Btn small disabled={busy || asking} onClick={() => setAsking(true)}>
            <Gauge /> {t("Ölç")}
          </Btn>
        )}
        {info?.maxRpm != null && (
          <span className="num ml-auto text-right">
            {info.startPercent ? t("{p}% ile dönmeye başlar", { p: info.startPercent }) : t("Hiç durmuyor")} · {t("en fazla {rpm} RPM", { rpm: fmt(info.maxRpm, 0) })}
          </span>
        )}
      </div>
      {blocked && <span className="text-faint">{blocked}</span>}
      {asking && (
        <Notice tone="warn">
          <div className="flex flex-col gap-2">
            <span>
              {t("Fan önce tam hıza çıkar, sonra kısa süre durur; bir iki dakika içinde eski ayarına döner. Isınma olursa hemen bırakılır.")} <b>{t("Bu girişe sıvı soğutma pompası bağlıysa ölçmeyin.")}</b>
            </span>
            <div className="flex gap-2">
              <Btn small variant="primary" onClick={() => start("measure")}>
                {t("Ölçümü başlat")}
              </Btn>
              <Btn small variant="ghost" onClick={() => setAsking(false)}>
                {t("Vazgeç")}
              </Btn>
            </div>
          </div>
        </Notice>
      )}
      {outcome && hasMessage(outcome) && <span className={cx("leading-snug", outcome === "noRestart" ? "text-hot" : "text-warn")}>{ENDED[outcome]}</span>}
    </div>
  );
}
