/** Bits of a modifier set, as the backend stores them. */
export const MOD_CTRL = 1;
export const MOD_ALT = 2;
export const MOD_SHIFT = 4;
export const MOD_WIN = 8;

interface KeyState {
  keyCode: number;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** A combination that never arrived; `vk` is null when only its modifiers were seen. */
export interface Missed {
  vk: number | null;
  mods: number;
}

export const isModifier = (vk: number) => [0x10, 0x11, 0x12, 0x5b, 0x5c, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5].includes(vk);
const isFunctionKey = (vk: number) => vk >= 0x70 && vk <= 0x87;

export const modsOf = (e: Omit<KeyState, "keyCode">) => (e.ctrlKey ? MOD_CTRL : 0) | (e.altKey ? MOD_ALT : 0) | (e.shiftKey ? MOD_SHIFT : 0) | (e.metaKey ? MOD_WIN : 0);

/**
 * Notices key combinations that another program took. Windows gives a registered shortcut to its
 * owner: the window in front sees the key come up but never go down. A keyboard hook (ours
 * included) can take both, and then only the modifiers are seen.
 */
export class KeyWatch {
  private down = new Set<number>();
  /** Modifiers of the combination being tried. */
  private mods = 0;
  /** Its key was seen, or already reported. */
  private settled = false;
  private released = false;

  reset() {
    this.down.clear();
    this.mods = 0;
    this.settled = false;
    this.released = false;
  }

  press(e: KeyState) {
    if (!isModifier(e.keyCode)) {
      this.down.add(e.keyCode);
      this.settled = true;
      return;
    }
    if (!this.mods || this.released) {
      this.mods = 0;
      this.settled = false;
      this.released = false;
    }
    this.mods |= modsOf(e);
  }

  release(e: KeyState): Missed | null {
    if (isModifier(e.keyCode)) {
      if (!this.mods || this.released || modsOf(e)) return null;
      this.released = true;
      return this.settled ? null : { vk: null, mods: this.mods };
    }
    const arrived = this.down.delete(e.keyCode);
    if (arrived) return null;
    // Any other lone key was pressed before the focus came here (Tab, Enter).
    if (!this.mods) return isFunctionKey(e.keyCode) ? { vk: e.keyCode, mods: 0 } : null;
    if (this.settled) return null;
    this.settled = true;
    return { vk: e.keyCode, mods: this.mods };
  }
}
