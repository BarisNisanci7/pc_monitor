import { useState } from "react";
import { ArrowRight, Pencil, Plus, Trash2 } from "lucide-react";
import { t } from "../lib/i18n";
import { comboName } from "../lib/keyNames";
import { toast, useSettings } from "../lib/store";
import type { KeyRemap, KeysConfig, Macro, MacroStep } from "../lib/types";
import { KeyCapture } from "./KeyCapture";
import { Badge, Btn, Field, Input, Modal, Notice, Switch, cx } from "./ui";
import { Group, SwitchRow } from "./SettingsRows";

const DEFAULTS: KeysConfig = { remapsEnabled: false, remaps: [], macrosEnabled: false, macros: [] };

function stepLabel(s: MacroStep): string {
  if (s.kind === "key") return comboName(s.vk, s.mods ?? 0);
  if (s.kind === "text") return `“${s.text}”`;
  return t("{ms} ms bekle", { ms: s.ms });
}

function MacroEditor({ initial, onSave, onClose }: { initial: Macro; onSave: (m: Macro) => void; onClose: () => void }) {
  const [m, setM] = useState<Macro>(initial);
  const [text, setText] = useState("");
  const [delay, setDelay] = useState("100");
  const set = (patch: Partial<Macro>) => setM((x) => ({ ...x, ...patch }));
  const add = (s: MacroStep) => set({ steps: [...m.steps, s] });
  const addText = () => {
    if (!text) return;
    add({ kind: "text", text });
    setText("");
  };
  const remove = (i: number) => set({ steps: m.steps.filter((_, j) => j !== i) });
  // Text still in the box counts as the last step, so that saving never drops it.
  const steps: MacroStep[] = text ? [...m.steps, { kind: "text", text }] : m.steps;
  const valid = m.name.trim() && m.vk && steps.length;

  return (
    <Modal title={initial.name ? t("Makro — {name}", { name: initial.name }) : t("Yeni makro")} onClose={onClose} wide>
      <div className="flex flex-col gap-1">
        <Field label={t("Ad")}>
          <Input className="w-56" value={m.name} onChange={(e) => set({ name: e.target.value })} maxLength={40} />
        </Field>
        <Field label={t("Kısayol")} hint={t("Ctrl / Alt / Shift ile birlikte basın; tek başına F-tuşları da olur.")}>
          <KeyCapture vk={m.vk} mods={m.mods} withMods onChange={(vk, mods) => set({ vk, mods })} placeholder={t("Kısayol seç")} />
        </Field>
      </div>
      <div className="mt-3 text-xs font-medium text-dim">{t("Adımlar")}</div>
      <ol className="mt-2 flex flex-col gap-1.5">
        {m.steps.map((s, i) => (
          <li key={i} className="flex items-center gap-2 rounded-lg border border-line bg-panel2 px-3 py-1.5 text-[13px]">
            <span className="num w-5 text-faint">{i + 1}.</span>
            <Badge tone={s.kind === "delay" ? "dim" : s.kind === "text" ? "blue" : "accent"}>{s.kind === "key" ? t("Tuş") : s.kind === "text" ? t("Metin") : t("Bekle")}</Badge>
            <span className="min-w-0 truncate">{stepLabel(s)}</span>
            <Btn small variant="ghost" className="ml-auto" onClick={() => remove(i)} title={t("Adımı sil")}>
              <Trash2 />
            </Btn>
          </li>
        ))}
        {!m.steps.length && <li className="text-xs text-faint">{t("Henüz adım yok — aşağıdan ekleyin.")}</li>}
      </ol>
      <div className="mt-3 flex flex-col gap-2 border-t border-line/60 pt-3">
        <div className="flex flex-wrap items-center gap-2 text-xs text-dim">
          <span className="w-16">{t("Tuş ekle")}</span>
          <KeyCapture vk={0} withMods onChange={(vk, mods) => add({ kind: "key", vk, mods })} placeholder={t("Tuşa / kombinasyona bas")} />
        </div>
        <div className="flex flex-wrap items-center gap-2 text-xs text-dim">
          <span className="w-16">{t("Metin ekle")}</span>
          <Input className="h-8 w-64" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && addText()} maxLength={500} placeholder={t("ör. gg wp")} />
          <Btn small disabled={!text} onClick={addText}>
            <Plus /> {t("Ekle")}
          </Btn>
        </div>
        <div className="flex flex-wrap items-center gap-2 text-xs text-dim">
          <span className="w-16">{t("Bekleme")}</span>
          <Input className="h-8 w-24" type="number" min={0} max={10000} value={delay} onChange={(e) => setDelay(e.target.value)} />
          <span>ms</span>
          <Btn small onClick={() => add({ kind: "delay", ms: Math.min(10000, Math.max(0, Math.round(Number(delay) || 0))) })}>
            <Plus /> {t("Ekle")}
          </Btn>
        </div>
      </div>
      <div className="mt-4 flex justify-end gap-2">
        <Btn variant="ghost" onClick={onClose}>
          {t("Vazgeç")}
        </Btn>
        <Btn variant="primary" disabled={!valid} onClick={() => onSave({ ...m, name: m.name.trim(), steps })}>
          {t("Kaydet")}
        </Btn>
      </div>
    </Modal>
  );
}

/** Key remaps and keyboard macros, run by the app's own keyboard hook. */
export function KeysCard() {
  const [settings, update] = useSettings();
  const [editing, setEditing] = useState<Macro | null>(null);
  if (!settings) return null;
  const cfg: KeysConfig = { ...DEFAULTS, ...settings.keys };
  const save = (patch: Partial<KeysConfig>) => update({ keys: { ...cfg, ...patch } });

  const setRemap = (i: number, r: KeyRemap) => save({ remaps: cfg.remaps.map((x, j) => (j === i ? r : x)) });
  const addRemap = () => save({ remaps: [...cfg.remaps, { from: 0x14, to: 0 }].filter((r, i, all) => all.findIndex((o) => o.from === r.from) === i) });

  const saveMacro = (m: Macro) => {
    const exists = cfg.macros.some((x) => x.id === m.id);
    const clash = cfg.macros.find((x) => x.id !== m.id && x.enabled && x.vk === m.vk && x.mods === m.mods);
    if (clash) {
      toast(t("Bu kısayol “{name}” makrosunda kullanılıyor", { name: clash.name }), "error");
      return;
    }
    save({ macros: exists ? cfg.macros.map((x) => (x.id === m.id ? m : x)) : [...cfg.macros, m] });
    setEditing(null);
  };

  return (
    <>
      <Notice>{t("Bazı çevrimiçi oyunların hile önleme sistemleri (ör. Vanguard, FACEIT) yazılımla gönderilen tuşları ve makroları yasaklayabilir. Rekabetçi oyunlarda kullanmadan önce oyunun kurallarına bakın.")}</Notice>
      <Group title={t("Makrolar")}>
        <SwitchRow checked={cfg.macrosEnabled} onChange={(v) => save({ macrosEnabled: v })} label={t("Makroları kullan")} hint={t("Kısayola basınca tuş, metin ve bekleme adımlarını sırayla gönderir.")} />
        {cfg.macros.map((m) => (
          <div key={m.id} className={cx("flex items-center gap-2 px-4 py-2.5 text-[13px]", !cfg.macrosEnabled && "opacity-50")}>
            <span className="truncate font-medium">{m.name}</span>
            <Badge>{comboName(m.vk, m.mods)}</Badge>
            <span className="shrink-0 text-xs text-dim">{t(m.steps.length === 1 ? "{n} adım@@1" : "{n} adım", { n: m.steps.length })}</span>
            <Btn small variant="ghost" className="ml-auto" onClick={() => setEditing(m)} title={t("Düzenle")}>
              <Pencil />
            </Btn>
            <Btn small variant="ghost" onClick={() => save({ macros: cfg.macros.filter((x) => x.id !== m.id) })} title={t("Sil")}>
              <Trash2 />
            </Btn>
            <span className="ml-2 flex" title={m.enabled ? t("Etkin") : t("Kapalı")}>
              <Switch checked={m.enabled} label={m.name} onChange={(v) => save({ macros: cfg.macros.map((x) => (x.id === m.id ? { ...x, enabled: v } : x)) })} />
            </span>
          </div>
        ))}
        <div className="px-4 py-3">
          <Btn small onClick={() => setEditing({ id: Math.random().toString(36).slice(2, 10), name: "", enabled: true, vk: 0, mods: 0, steps: [] })}>
            <Plus /> {t("Makro ekle")}
          </Btn>
        </div>
      </Group>
      <Group title={t("Tuş yeniden atama")}>
        <SwitchRow checked={cfg.remapsEnabled} onChange={(v) => save({ remapsEnabled: v })} label={t("Atamaları kullan")} hint={t("Bir tuşa basınca başka bir tuş gönderilir ya da tuş tamamen kapatılır.")} />
        {cfg.remaps.map((r, i) => (
          <div key={i} className={cx("flex items-center gap-2 px-4 py-2.5", !cfg.remapsEnabled && "opacity-50")}>
            <KeyCapture vk={r.from} label={t("Basılan tuş")} onChange={(vk) => setRemap(i, { ...r, from: vk })} />
            <ArrowRight className="size-4 shrink-0 text-faint" />
            <KeyCapture vk={r.to} label={t("Gönderilen tuş")} onChange={(vk) => setRemap(i, { ...r, to: vk })} placeholder={t("Devre dışı")} />
            {r.to !== 0 && (
              <Btn small variant="ghost" onClick={() => setRemap(i, { ...r, to: 0 })} title={t("Tuşu kapat")}>
                {t("Kapat@@tuş")}
              </Btn>
            )}
            <Btn small variant="ghost" className="ml-auto" onClick={() => save({ remaps: cfg.remaps.filter((_, j) => j !== i) })} title={t("Sil")}>
              <Trash2 />
            </Btn>
          </div>
        ))}
        <div className="px-4 py-3">
          <Btn small onClick={addRemap}>
            <Plus /> {t("Atama ekle")}
          </Btn>
        </div>
      </Group>
      {editing && <MacroEditor initial={editing} onSave={saveMacro} onClose={() => setEditing(null)} />}
    </>
  );
}
