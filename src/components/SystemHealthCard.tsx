import type { ReactNode } from "react";
import { api } from "../lib/api";
import { locale, t } from "../lib/i18n";
import { usePoll } from "../lib/store";
import type { HardwareErrors, PcieLink, SystemHealth } from "../lib/types";
import { Group } from "./SettingsRows";
import { Badge, Empty, cx } from "./ui";

type Tone = "ok" | "warn" | "hot" | "dim";
type Line = { name: string; value?: ReactNode; badge?: string; tone?: Tone; hint?: string };

const lanes = (gen: number, width: number) => `PCIe ${gen}.0 x${width}`;

function linkLine(name: string, l: PcieLink): Line {
  const own = lanes(l.ownGen, l.ownWidth);
  const line = { name, value: lanes(l.gen, l.width) };
  switch (l.state) {
    case "ok":
      return { ...line, badge: t("Tam hızda"), tone: "ok" };
    case "slow":
      return { ...line, badge: t("Yavaş@@bağlantı"), tone: "warn", hint: t("Yük altında bile bu hızda kaldı; {own} destekliyor. Kart tam oturmamış, araya uzatma kablosu (riser) girmiş ya da hız BIOS'ta elle düşürülmüş olabilir.", { own }) };
    case "narrow":
      return { ...line, badge: t("Hat eksik"), tone: "warn", hint: t("{own} destekliyor. Yanlış yuvada ya da tam oturmamış olabilir; bazı anakartlar başka bir yuva dolunca hatları böler.", { own }) };
    case "idle":
      return { ...line, badge: t("Boşta"), tone: "dim", hint: t("Boşta güç tasarrufu için yavaşlar. Bir oyundan sonra çıktığı en yüksek hız burada görünür.") };
    case "limited":
      return { ...line, badge: t("Yuvanın sınırı"), tone: "dim", hint: t("{own} destekliyor ama yuva bu kadarını veriyor. Arıza değildir.", { own }) };
  }
}

const PART: Record<HardwareErrors["part"], { name: string; hint: string }> = {
  cpu: { name: t("İşlemci hatası"), hint: t("Hız aşırtma, voltaj düşürme (Curve Optimizer) ya da yüksek bellek hızı neden olabilir; bunları geri alıp deneyin.") },
  memory: { name: t("Bellek hatası"), hint: t("BIOS'ta EXPO / XMP'yi kapatıp deneyin. Sürerse modülleri tek tek deneyin.") },
  pcie: { name: t("PCIe hatası"), hint: t("Ekran kartını ve SSD'leri çıkarıp yeniden takın; uzatma kablosu (riser) varsa onsuz deneyin.") },
  other: { name: t("Donanım hatası"), hint: t("Windows hangi parça olduğunu yazmamış. Ayrıntısı Olay Görüntüleyicisi'nde, Sistem günlüğündeki WHEA-Logger kaydında.") },
};

function errorLines(errors: HardwareErrors[] | null): Line[] {
  const name = t("Donanım hataları (WHEA)");
  if (!errors) return [{ name, badge: t("Okunamadı"), tone: "dim" }];
  if (!errors.length) return [{ name, value: t("son 30 gün"), badge: t("Yok"), tone: "ok" }];
  return errors.map((e) => ({
    name: PART[e.part].name,
    value: t("{n} kez · son {when}", { n: e.count, when: new Date(e.last).toLocaleString(locale(), { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }) }),
    badge: e.fatal ? t("Ciddi") : t("Düzeltildi"),
    tone: e.fatal ? "hot" : "warn",
    hint: PART[e.part].hint,
  }));
}

function linesOf(h: SystemHealth): Line[] {
  const out: Line[] = [];
  const m = h.memory;
  if (m) {
    out.push({
      name: t("Bellek hızı"),
      value: [m.kind, m.modules === 1 ? t("1 modül") : t("{n} modül", { n: m.modules }), `${m.speed} MT/s`].filter(Boolean).join(" · "),
      ...(m.slow
        ? { badge: t("Yavaş@@bellek"), tone: "warn", hint: t("Bu modüller {rated} MT/s için satılıyor. BIOS'ta EXPO / XMP açılınca bu hıza çıkar. Kararlılık için bilerek düşürdüyseniz sorun değildir.", { rated: m.rated ?? 0 }) }
        : m.rated
          ? { badge: t("Tam hızda"), tone: "ok" }
          : { hint: t("Modüllerin satıldığı hız parça numarasından anlaşılamadı; EXPO / XMP'nin açık olup olmadığına BIOS'tan bakabilirsiniz.") }),
    });
  }
  for (const g of h.gpus) {
    if (g.rebar != null) {
      out.push({
        name: h.gpus.length > 1 ? `Resizable BAR · ${g.name}` : "Resizable BAR",
        ...(g.rebar
          ? { badge: t("Açık"), tone: "ok" }
          : g.rebarExpected
            ? { badge: t("Kapalı"), tone: "warn", hint: t("Ekran kartınız destekliyor. BIOS'ta \"Above 4G Decoding\" ve \"Re-Size BAR\" açılınca bazı oyunlarda FPS artar.") }
            : { badge: t("Kart desteklemiyor"), tone: "dim" }),
      });
    }
    if (g.link) out.push(linkLine(g.name, g.link));
  }
  for (const s of h.ssds) out.push(linkLine(s.name, s.link));
  const security = t("Windows 11 ve hile korumalı bazı oyunlar ister; BIOS'tan açılır.");
  out.push({
    name: "Secure Boot",
    ...(h.secureBoot ? { badge: t("Açık"), tone: "ok" } : { badge: h.secureBoot == null ? t("Kullanılamıyor") : t("Kapalı"), tone: "dim", hint: h.secureBoot == null ? t("Windows eski BIOS kipinde kurulmuş; Secure Boot yalnızca UEFI kipinde çalışır.") : security }),
  });
  out.push({
    name: "TPM",
    value: h.tpm ?? undefined,
    ...(h.tpm === "2.0" ? { badge: t("Açık"), tone: "ok" } : { badge: h.tpm ? t("Eski sürüm") : t("Bulunamadı"), tone: "dim", hint: security }),
  });
  return out.concat(errorLines(h.errors));
}

export const useSystemHealth = () => usePoll<SystemHealth>(() => api.getHealth(), 60_000);

const needsLook = (l: Line) => l.tone === "warn" || l.tone === "hot";

/** How many things deserve a look. */
export const healthIssues = (h: SystemHealth | null) => (h ? linesOf(h).filter(needsLook).length : 0);

/** Settings of the computer itself that often stay wrong unnoticed, and hardware errors. */
export function SystemHealthCard({ health: { data, error } }: { health: ReturnType<typeof useSystemHealth> }) {
  const issues = healthIssues(data);
  // What deserves a look comes first.
  const lines = data ? linesOf(data).sort((a, b) => Number(needsLook(b)) - Number(needsLook(a))) : [];
  return (
    <Group title={t("Sistem Sağlığı")} right={data && <Badge tone={issues ? "warn" : "ok"}>{issues ? t("{n} konu", { n: issues }) : t("Sorun yok")}</Badge>}>
      {data ? (
        lines.map((l, i) => (
          <div key={i} className="min-h-11 px-4 py-2.5 text-[13px]">
            <div className="flex items-center gap-3">
              <span className="min-w-0 text-dim">{l.name}</span>
              <span className="num ml-auto shrink-0">{l.value}</span>
              {l.badge && <Badge tone={l.tone}>{l.badge}</Badge>}
            </div>
            {l.hint && <p className={cx("mt-1 text-xs leading-relaxed", needsLook(l) ? "text-text/80" : "text-dim")}>{l.hint}</p>}
          </div>
        ))
      ) : (
        <Empty>{error ?? t("Okunuyor…")}</Empty>
      )}
    </Group>
  );
}
