import { useRef, useState } from "react";
import { t } from "../lib/i18n";
import { comboName, vkName } from "../lib/keyNames";
import { KeyWatch, isModifier, modsOf, type Missed } from "../lib/keyWatch";
import { useSettings } from "../lib/store";
import type { Settings } from "../lib/types";
import { cx } from "./ui";

/** The app's own global shortcuts and what each one does. */
function ownShortcuts(s: Settings): [string, string][] {
  return [
    [s.overlay.hotkey, t("Oyun içi göstergeyi aç / kapat")],
    [s.benchmarkHotkey, t("Benchmark kaydını başlat / bitir")],
    [s.shortcuts.nextProfile, t("Sonraki hızlı profil")],
    [s.shortcuts.turbo, t("Turbo soğutma")],
    [s.shortcuts.lights, t("Işıkları kapat / aç")],
  ];
}

function explain(m: Missed, s: Settings | null): string {
  const combo = comboName(m.vk, m.mods);
  if (m.vk == null) return t("Yalnızca {combo} algılandı. Yanında bir tuşa da bastıysanız o kısayolu başka bir program ya da bir makro kullanıyordur; başka bir kısayol seçin.", { combo });
  const same = combo.replaceAll(" ", "").toLowerCase();
  const own = s && ownShortcuts(s).find(([keys]) => keys.replaceAll(" ", "").toLowerCase() === same);
  if (own) return t("{combo} PC Monitor'de “{name}” için kullanılıyor. Başka bir kısayol seçin.", { combo, name: own[1] });
  return t("{combo} kısayolunu başka bir program kullanıyor. Başka bir kısayol seçin.", { combo });
}

/** Tells why nothing happens when the keys pressed belong to another program. */
export function useMissedKeys() {
  const [settings] = useSettings();
  const watch = useRef(new KeyWatch());
  const [missed, setMissed] = useState<Missed | null>(null);
  return {
    press: (e: React.KeyboardEvent) => watch.current.press(e),
    /** True when the keys released never arrived. */
    release: (e: React.KeyboardEvent): boolean => {
      const m = watch.current.release(e);
      if (m) setMissed(m);
      return !!m;
    },
    leave: () => watch.current.reset(),
    clear: () => setMissed(null),
    message: missed && (
      <p role="alert" className="max-w-56 text-right text-xs leading-snug text-warn">
        {explain(missed, settings)}
      </p>
    ),
  };
}

/** A button that records the next key (and, for hotkeys, the modifiers held with it). */
export function KeyCapture({ vk, mods = 0, withMods, onChange, placeholder, label }: { vk: number; mods?: number; withMods?: boolean; onChange: (vk: number, mods: number) => void; placeholder?: string; label?: string }) {
  const [listening, setListening] = useState(false);
  const missed = useMissedKeys();
  const text = listening ? t("Bir tuşa basın…") : vk ? (withMods ? comboName(vk, mods) : vkName(vk)) : placeholder ?? t("Seç");
  return (
    <div className="flex flex-col items-end gap-1.5">
      <button
        type="button"
        aria-label={label && `${label}: ${text}`}
        className={cx(
          "num h-8 min-w-28 cursor-pointer rounded-lg border px-3 text-[13px] transition",
          listening ? "border-accent bg-accent/10 text-accent" : "border-line2 bg-panel2 hover:border-faint",
        )}
        onClick={() => setListening(true)}
        onBlur={() => {
          setListening(false);
          missed.leave();
        }}
        onKeyDown={(e) => {
          missed.press(e);
          if (!listening) return;
          e.preventDefault();
          e.stopPropagation();
          const code = e.keyCode;
          if (withMods && isModifier(code)) return; // wait for the actual key
          missed.clear();
          onChange(code, withMods ? modsOf(e) : 0);
          setListening(false);
        }}
        onKeyUp={(e) => {
          // Stops listening too: a macro that ran instead would type into this box.
          if (missed.release(e)) setListening(false);
        }}
      >
        {text}
      </button>
      {missed.message}
    </div>
  );
}
