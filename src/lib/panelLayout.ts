import { t } from "./i18n";
import type { PanelLayout, PanelWidget, PanelWidgetId } from "./types";

export const PANEL_WIDGETS: { id: PanelWidgetId; label: string }[] = [
  { id: "fps", label: t("Kare hızı") },
  { id: "cpu", label: t("İşlemci") },
  { id: "gpu", label: t("Ekran kartı") },
  { id: "memory", label: t("Bellek") },
  { id: "temps", label: t("Sıcaklıklar") },
  { id: "power", label: t("Güç tüketimi") },
  { id: "fans", label: t("Fanlar") },
  { id: "cores", label: t("Çekirdek yükleri") },
  { id: "network", label: t("Ağ") },
  { id: "clock", label: t("Saat") },
];

const w = (id: PanelWidgetId, width = 1, h = 1): PanelWidget => ({ id, w: width, h });

export const PANEL_PRESETS: { name: string; layout: PanelLayout }[] = [
  {
    name: t("Varsayılan"),
    layout: { columns: 3, widgets: [w("fps"), w("cpu"), w("gpu"), w("memory"), w("temps"), w("power"), w("fans"), w("cores", 2)] },
  },
  {
    name: t("Oyun"),
    layout: { columns: 3, widgets: [w("fps", 2, 2), w("cpu"), w("gpu"), w("temps", 2), w("power"), w("network"), w("clock", 2)] },
  },
  {
    name: t("Mini ekran"),
    layout: { columns: 2, widgets: [w("cpu"), w("gpu"), w("temps", 2), w("clock", 2)] },
  },
  {
    name: t("Dikey ekran"),
    layout: { columns: 1, widgets: [w("clock"), w("fps"), w("cpu"), w("gpu"), w("temps"), w("network")] },
  },
];

export const DEFAULT_LAYOUT = PANEL_PRESETS[0].layout;

export interface Placed extends PanelWidget {
  col: number;
  row: number;
}

/**
 * Places widgets in order on a grid `columns` wide: each goes to the first free spot
 * (top to bottom, left to right) where it fits. Widths wider than the grid are clipped.
 */
export function packLayout(layout: PanelLayout): { placed: Placed[]; rows: number } {
  const cols = Math.max(1, layout.columns);
  const taken: boolean[][] = [];
  const free = (r: number, c: number, wd: number, h: number) => {
    for (let y = r; y < r + h; y++) for (let x = c; x < c + wd; x++) if (taken[y]?.[x]) return false;
    return true;
  };
  const placed: Placed[] = [];
  for (const item of layout.widgets) {
    const wd = Math.min(Math.max(1, item.w), cols);
    const h = Math.max(1, item.h);
    let done = false;
    for (let r = 0; !done; r++) {
      for (let c = 0; c + wd <= cols && !done; c++) {
        if (free(r, c, wd, h)) {
          for (let y = r; y < r + h; y++) {
            taken[y] = taken[y] ?? [];
            for (let x = c; x < c + wd; x++) taken[y][x] = true;
          }
          placed.push({ ...item, w: wd, h, col: c, row: r });
          done = true;
        }
      }
    }
  }
  return { placed, rows: Math.max(1, ...placed.map((p) => p.row + p.h)) };
}
