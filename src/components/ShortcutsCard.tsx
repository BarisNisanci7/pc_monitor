import { t } from "../lib/i18n";
import { useSettings } from "../lib/store";
import type { Shortcuts } from "../lib/types";
import { HotkeyInput } from "./HotkeyInput";
import { Group, NumberRow, Row } from "./SettingsRows";

const ROWS: { key: keyof Shortcuts; label: string; hint: string }[] = [
  { key: "nextProfile", label: t("Sonraki hızlı profil"), hint: t("Sessiz, Dengeli, Performans sırasıyla geçer; hangisine geçtiğini bildirimle söyler.") },
  { key: "turbo", label: t("Turbo soğutma"), hint: t("Bütün fanlar 2 dakika tam hızda; yeniden basınca biter.") },
  { key: "lights", label: t("Işıkları kapat / aç"), hint: t("Açınca seçtiğiniz aydınlatma geri gelir.") },
];

/** Every global shortcut in one place; most are in the tray menu too. */
export function ShortcutsCard() {
  const [settings, update] = useSettings();
  if (!settings) return null;
  const osd = t("Oyun içi göstergeyi aç / kapat");
  const bench = t("Benchmark kaydını başlat / bitir");
  return (
    <Group note={t("Kutuya tıklayıp tuş kombinasyonuna basın. Seçtiğiniz tuşlar PC Monitor açıkken diğer programlarda çalışmaz. Aynı işler tepsi simgesinin sağ tık menüsünde de var.")}>
      {ROWS.map((r) => (
        <Row key={r.key} label={r.label} hint={r.hint}>
          <HotkeyInput label={r.label} value={settings.shortcuts[r.key]} onChange={(v) => update({ shortcuts: { ...settings.shortcuts, [r.key]: v } })} />
        </Row>
      ))}
      <Row label={osd}>
        <HotkeyInput label={osd} value={settings.overlay.hotkey} onChange={(v) => update({ overlay: { ...settings.overlay, hotkey: v } })} />
      </Row>
      <Row label={bench}>
        <HotkeyInput label={bench} value={settings.benchmarkHotkey} onChange={(v) => update({ benchmarkHotkey: v })} />
      </Row>
      <NumberRow
        label={t("Benchmark kaydının süresi")}
        hint={t("Kısayolla başlayan kayıt bu süre sonunda kendiliğinden biter.")}
        unit={t("sn@@birim")}
        value={settings.benchmarkSeconds}
        min={5}
        max={600}
        fix={(n) => Math.min(600, Math.max(5, n || 30))}
        onCommit={(n) => update({ benchmarkSeconds: n })}
      />
    </Group>
  );
}
