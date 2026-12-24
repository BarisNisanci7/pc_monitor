import { t } from "../lib/i18n";
import { useMissedKeys } from "./KeyCapture";
import { Btn, Input } from "./ui";

/** The combination held down, e.g. "Ctrl+Alt+P"; null while only modifiers are. */
function comboFromEvent(e: React.KeyboardEvent): string | null {
  const k = e.key;
  if (["Control", "Shift", "Alt", "AltGraph", "Meta"].includes(k)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  let key = k.length === 1 ? k.toUpperCase() : k;
  if (key === " ") key = "Space";
  // Ctrl+Alt is AltGr on many keyboards: there T types "₺" and Q types "@". Take the key itself.
  if (key.length === 1 && !/[A-Z0-9]/.test(key)) key = /^(?:Key|Digit)(.)$/.exec(e.code)?.[1] ?? key;
  // function keys may stand alone; other keys need at least one modifier
  if (!parts.length && !/^F\d{1,2}$/.test(key)) return null;
  parts.push(key);
  return parts.join("+");
}

/** Records a global shortcut; "" = none. */
export function HotkeyInput({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) {
  const missed = useMissedKeys();
  const set = (v: string) => {
    missed.clear();
    onChange(v);
  };
  return (
    <div className="flex flex-col items-end gap-1.5">
      <div className="flex gap-1.5">
        <Input
          className="num w-36 text-center"
          aria-label={label}
          value={value}
          readOnly
          placeholder={t("Tuşa basın…")}
          onKeyDown={(e) => {
            missed.press(e);
            // Tab on its own moves on to the next field.
            if (e.key === "Tab" && !e.ctrlKey && !e.altKey) return;
            e.preventDefault();
            const c = comboFromEvent(e);
            if (c) set(c);
          }}
          onKeyUp={(e) => missed.release(e)}
          onBlur={missed.leave}
        />
        <Btn disabled={!value} onClick={() => set("")}>
          {t("Kaldır")}
        </Btn>
      </div>
      {missed.message}
    </div>
  );
}
