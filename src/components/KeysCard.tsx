import { useState } from "react";
import { ArrowRight, Keyboard, Pencil, Plus, Trash2 } from "lucide-react";
import { t } from "../lib/i18n";
import { useSettings } from "../lib/store";
import { toast } from "../lib/store";
import type { KeyRemap, KeysConfig, Macro, MacroStep } from "../lib/types";
import { Badge, Btn, Card, Field, Input, Modal, Toggle, cx } from "./ui";

export const MOD_CTRL = 1;
export const MOD_ALT = 2;
export const MOD_SHIFT = 4;
export const MOD_WIN = 8;

const DEFAULTS: KeysConfig = { remapsEnabled: false, remaps: [], macrosEnabled: false, macros: [] };

const NAMES: Record<number, string> = {
  0x08: "Backspace", 0x09: "Tab", 0x0d: "Enter", 0x10: "Shift", 0x11: "Ctrl", 0x12: "Alt", 0x13: "Pause", 0x14: "Caps Lock",
  0x1b: "Esc", 0x20: t("Boşluk"), 0x21: "Page Up", 0x22: "Page Down", 0x23: "End", 0x24: "Home", 0x25: "←", 0x26: "↑", 0x27: "→",
  0x28: "↓", 0x2c: "Print Screen", 0x2d: "Insert", 0x2e: "Delete", 0x5b: t("Sol Win"), 0x5c: t("Sağ Win"), 0x5d: t("Menü"),
  0x6a: "Num *", 0x6b: "Num +", 0x6d: "Num -", 0x6e: "Num ,", 0x6f: "Num /", 0x90: "Num Lock", 0x91: "Scroll Lock",
  0xa0: t("Sol Shift"), 0xa1: t("Sağ Shift"), 0xa2: t("Sol Ctrl"), 0xa3: t("Sağ Ctrl"), 0xa4: t("Sol Alt"), 0xa5: t("Sağ Alt"),
  0xad: t("Ses kapat"), 0xae: t("Ses -"), 0xaf: t("Ses +"), 0xb0: t("Sonraki parça"), 0xb1: t("Önceki parça"), 0xb3: t("Oynat/Duraklat"),
  0xba: "Ş", 0xbb: "=", 0xbc: "Ö", 0xbd: "-", 0xbe: "Ç", 0xbf: "Ö/.", 0xc0: "\"", 0xdb: "Ğ", 0xdc: ",", 0xdd: "Ü", 0xde: "İ", 0xe2: "<",
};

export function vkName(vk: number): string {
  if (NAMES[vk]) return NAMES[vk];
  if ((vk >= 0x30 && vk <= 0x39) || (vk >= 0x41 && vk <= 0x5a)) return String.fromCharCode(vk);
  if (vk >= 0x60 && vk <= 0x69) return `Num ${vk - 0x60}`;
  if (vk >= 0x70 && vk <= 0x87) return `F${vk - 0x6f}`;
  return t("Tuş {vk}", { vk });
}

export function comboName(vk: number, mods: number): string {
  const parts = [];
  if (mods & MOD_CTRL) parts.push("Ctrl");
  if (mods & MOD_ALT) parts.push("Alt");
  if (mods & MOD_SHIFT) parts.push("Shift");
  if (mods & MOD_WIN) parts.push("Win");
  parts.push(vkName(vk));
  return parts.join(" + ");
}

const isModifier = (vk: number) => [0x10, 0x11, 0x12, 0x5b, 0x5c, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5].includes(vk);

/** A button that records the next key (and, for hotkeys, the modifiers held with it). */
function KeyCapture({ vk, mods = 0, withMods, onChange, placeholder }: { vk: number; mods?: number; withMods?: boolean; onChange: (vk: number, mods: number) => void; placeholder?: string }) {
  const [listening, setListening] = useState(false);
  return (
    <button
      type="button"
      className={cx(
        "num h-8 min-w-28 rounded-lg border px-3 text-[13px] transition",
        listening ? "border-accent bg-accent/10 text-accent" : "border-line2 bg-panel2 hover:border-faint",
      )}
      onClick={() => setListening(true)}
      onBlur={() => setListening(false)}
      onKeyDown={(e) => {
        if (!listening) return;
        e.preventDefault();
        e.stopPropagation();
        const code = e.keyCode;
        if (withMods && isModifier(code)) return; // wait for the actual key
        const m = withMods ? (e.ctrlKey ? MOD_CTRL : 0) | (e.altKey ? MOD_ALT : 0) | (e.shiftKey ? MOD_SHIFT : 0) | (e.metaKey ? MOD_WIN : 0) : 0;
        onChange(code, m);
        setListening(false);
      }}
    >
      {listening ? t("Bir tuşa basın…") : vk ? (withMods ? comboName(vk, mods) : vkName(vk)) : placeholder ?? t("Seç")}
    </button>
  );
}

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
  const remove = (i: number) => set({ steps: m.steps.filter((_, j) => j !== i) });
  const valid = m.name.trim() && m.vk && m.steps.length;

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
          <Input className="h-8 w-64" value={text} onChange={(e) => setText(e.target.value)} maxLength={500} placeholder={t("ör. gg wp")} />
          <Btn small disabled={!text} onClick={() => (add({ kind: "text", text }), setText(""))}>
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
        <Btn variant="primary" disabled={!valid} onClick={() => onSave({ ...m, name: m.name.trim() })}>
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
    <Card title={t("Makrolar ve Tuşlar")} icon={<Keyboard />} className="col-span-12">
      <div className="mb-3 rounded-lg border border-warn/30 bg-warn/5 px-3 py-2 text-xs leading-relaxed text-warn">
        {t("Bazı çevrimiçi oyunların hile önleme sistemleri (ör. Vanguard, FACEIT) yazılımla gönderilen tuşları ve makroları yasaklayabilir. Rekabetçi oyunlarda kullanmadan önce oyunun kurallarına bakın.")}
      </div>
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <div>
          <Toggle checked={cfg.remapsEnabled} onChange={(v) => save({ remapsEnabled: v })} label={t("Tuş yeniden atama")} hint={t("Bir tuşa basınca başka bir tuş gönderilir ya da tuş tamamen kapatılır.")} />
          <div className="mt-2 flex flex-col gap-2">
            {cfg.remaps.map((r, i) => (
              <div key={i} className="flex items-center gap-2">
                <KeyCapture vk={r.from} onChange={(vk) => setRemap(i, { ...r, from: vk })} />
                <ArrowRight className="size-4 text-faint" />
                <KeyCapture vk={r.to} onChange={(vk) => setRemap(i, { ...r, to: vk })} placeholder={t("Devre dışı")} />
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
            <Btn small className="self-start" onClick={addRemap}>
              <Plus /> {t("Atama ekle")}
            </Btn>
          </div>
        </div>
        <div>
          <Toggle checked={cfg.macrosEnabled} onChange={(v) => save({ macrosEnabled: v })} label={t("Makrolar")} hint={t("Kısayola basınca tuş, metin ve bekleme adımlarını sırayla gönderir.")} />
          <div className="mt-2 flex flex-col gap-1.5">
            {cfg.macros.map((m) => (
              <div key={m.id} className="flex items-center gap-2 rounded-lg border border-line bg-panel2 px-3 py-1.5 text-[13px]">
                <button
                  type="button"
                  role="switch"
                  aria-checked={m.enabled}
                  title={m.enabled ? t("Etkin") : t("Kapalı")}
                  onClick={() => save({ macros: cfg.macros.map((x) => (x.id === m.id ? { ...x, enabled: !x.enabled } : x)) })}
                  className={cx("size-2.5 shrink-0 rounded-full", m.enabled ? "bg-ok" : "bg-line2")}
                />
                <span className="truncate font-medium">{m.name}</span>
                <Badge>{comboName(m.vk, m.mods)}</Badge>
                <span className="text-[11px] text-faint">{t(m.steps.length === 1 ? "{n} adım@@1" : "{n} adım", { n: m.steps.length })}</span>
                <Btn small variant="ghost" className="ml-auto" onClick={() => setEditing(m)} title={t("Düzenle")}>
                  <Pencil />
                </Btn>
                <Btn small variant="ghost" onClick={() => save({ macros: cfg.macros.filter((x) => x.id !== m.id) })} title={t("Sil")}>
                  <Trash2 />
                </Btn>
              </div>
            ))}
            <Btn
              small
              className="self-start"
              onClick={() => setEditing({ id: Math.random().toString(36).slice(2, 10), name: "", enabled: true, vk: 0, mods: 0, steps: [] })}
            >
              <Plus /> {t("Makro ekle")}
            </Btn>
          </div>
        </div>
      </div>
      {editing && <MacroEditor initial={editing} onSave={saveMacro} onClose={() => setEditing(null)} />}
    </Card>
  );
}
