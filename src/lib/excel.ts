import { save } from "@tauri-apps/plugin-dialog";
import { errText } from "./api";
import { toast } from "./store";
import { t } from "./i18n";

/** Asks where the workbook goes, has it written there and says so. */
export async function saveExcel(name: string, write: (path: string) => Promise<void>): Promise<void> {
  const day = new Date().toLocaleDateString("sv-SE"); // YYYY-MM-DD, local
  try {
    const path = await save({ defaultPath: `pc-monitor-${name}-${day}.xlsx`, filters: [{ name: "Excel", extensions: ["xlsx"] }] });
    if (!path) return;
    await write(path);
    toast(t("Excel dosyası kaydedildi: {path}", { path }), "ok");
  } catch (e) {
    toast(errText(e), "error");
  }
}
