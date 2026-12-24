import { t } from "./i18n";
import { MOD_ALT, MOD_CTRL, MOD_SHIFT, MOD_WIN } from "./keyWatch";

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

/** "Ctrl + Alt + M"; only the modifiers when there is no key yet. */
export function comboName(vk: number | null, mods: number): string {
  const parts = [];
  if (mods & MOD_CTRL) parts.push("Ctrl");
  if (mods & MOD_ALT) parts.push("Alt");
  if (mods & MOD_SHIFT) parts.push("Shift");
  if (mods & MOD_WIN) parts.push("Win");
  if (vk != null) parts.push(vkName(vk));
  return parts.join(" + ");
}
