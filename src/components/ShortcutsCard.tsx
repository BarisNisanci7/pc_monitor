import { Command } from "lucide-react";
import { t } from "../lib/i18n";
import { useSettings } from "../lib/store";
import type { Shortcuts } from "../lib/types";
import { HotkeyInput } from "./HotkeyInput";
import { Card, Field } from "./ui";

const ROWS: { key: keyof Shortcuts; label: string; hint: string }[] = [
  { key: "nextProfile", label: t("Sonraki hızlı profil"), hint: t("Sessiz, Dengeli, Performans sırasıyla geçer; hangisine geçtiğini bildirimle söyler.") },
  { key: "turbo", label: t("Turbo soğutma"), hint: t("Bütün fanlar 2 dakika tam hızda; yeniden basınca biter.") },
  { key: "lights", label: t("Işıkları kapat / aç"), hint: t("Açınca seçtiğiniz aydınlatma geri gelir.") },
];

/** Global shortcuts for what the tray menu offers too. */
export function ShortcutsCard() {
  const [settings, update] = useSettings();
  if (!settings) return null;
  return (
    <Card title={t("Kısayollar")} icon={<Command />} className="col-span-12 lg:col-span-6">
      {ROWS.map((r) => (
        <Field key={r.key} label={r.label} hint={r.hint}>
          <HotkeyInput label={r.label} value={settings.shortcuts[r.key]} onChange={(v) => update({ shortcuts: { ...settings.shortcuts, [r.key]: v } })} />
        </Field>
      ))}
      <p className="mt-2 text-xs leading-snug text-faint">
        {t("Kutuya tıklayıp tuş kombinasyonuna basın. Seçtiğiniz tuşlar PC Monitor açıkken diğer programlarda çalışmaz. Aynı işler tepsi simgesinin sağ tık menüsünde de var.")}
      </p>
    </Card>
  );
}
