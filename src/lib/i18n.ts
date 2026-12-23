/**
 * UI language. Turkish is the source language: every user-visible string is written in
 * Turkish and wrapped in t("..."); in English the Turkish text is looked up in the
 * dictionaries under ./i18n/ (falls back to the Turkish text when missing).
 *
 * Placeholders: t("{name} kapandı", { name }) — the same {name} appears in the English text.
 * Messages that come from the Rust side (errors, optimizer log) go through tb(), which also
 * matches dictionary keys with placeholders as patterns: "{game} algılandı" matches
 * "Cyberpunk 2077 algılandı" and fills {game} in the English text.
 *
 * The language is read once at start-up (localStorage, mirrored from Settings.language);
 * changing it reloads the window, so module-level constants that call t() are fine.
 */
import { EN } from "./i18n/index";

export type Lang = "tr" | "en";

const KEY = "pcm.lang";

function initial(): Lang {
  try {
    const v = localStorage.getItem(KEY);
    if (v === "tr" || v === "en") return v;
  } catch {
    /* storage unavailable */
  }
  return "en"; // new installs start in English, like Settings.language
}

const lang: Lang = initial();
// CSS text-transform follows the document language (Turkish uppercases "i" to "İ").
if (typeof document !== "undefined") document.documentElement.lang = lang;

export function getLang(): Lang {
  return lang;
}

/** Locale for number / date formatting. */
export function locale(): string {
  return lang === "en" ? "en-US" : "tr-TR";
}

/** Switches the language; reloads this window when it changes. */
export function setLang(l: Lang) {
  try {
    localStorage.setItem(KEY, l);
  } catch {
    /* ignore */
  }
  if (l !== lang) location.reload();
}

function fill(s: string, vars?: Record<string, string | number | null | undefined>): string {
  if (!vars) return s;
  return s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k] ?? "") : m));
}

/**
 * Translate a UI string written in Turkish. A word whose English depends on where it is used
 * can carry a context after "@@" ("Sıcak@@renk" → "Warm", "Sıcak" → "Hot"); the context is
 * never shown in Turkish.
 */
export function t(tr: string, vars?: Record<string, string | number | null | undefined>): string {
  const at = tr.indexOf("@@");
  const base = at >= 0 ? tr.slice(0, at) : tr;
  const s = lang === "en" ? EN[tr] ?? EN[base] ?? base : base;
  return fill(s, vars);
}

// ---------- messages from the backend ----------

type Pattern = { re: RegExp; names: string[]; en: string };
let patterns: Pattern[] | null = null;

function compile(): Pattern[] {
  const out: Pattern[] = [];
  for (const [tr, en] of Object.entries(EN)) {
    if (!/\{\w+\}/.test(tr)) continue;
    const names: string[] = [];
    const body = tr
      .split(/(\{\w+\})/)
      .map((part) => {
        const m = /^\{(\w+)\}$/.exec(part);
        if (m) {
          names.push(m[1]);
          return "([\\s\\S]+?)";
        }
        return part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      })
      .join("");
    out.push({ re: new RegExp("^" + body + "$"), names, en });
  }
  // Longer (more specific) patterns first.
  return out.sort((a, b) => b.re.source.length - a.re.source.length);
}

/** Translate a message produced by the Rust side (exact match, then placeholder patterns). */
export function tb(msg: string): string {
  if (lang !== "en" || !msg) return msg;
  const exact = EN[msg];
  if (exact) return exact;
  patterns ??= compile();
  for (const p of patterns) {
    const m = p.re.exec(msg);
    if (m) {
      const vars: Record<string, string> = {};
      p.names.forEach((n, i) => (vars[n] = tb(m[i + 1])));
      return fill(p.en, vars);
    }
  }
  return msg;
}
