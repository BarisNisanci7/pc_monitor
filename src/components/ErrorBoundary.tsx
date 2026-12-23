import { Component } from "react";
import type { ReactNode } from "react";
import { XCircle } from "lucide-react";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { Btn } from "./ui";

/** Shows what went wrong instead of an empty window, and writes it to the log. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };

  static getDerivedStateFromError(error: unknown) {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: unknown, info: { componentStack?: string | null }) {
    const stack = error instanceof Error ? (error.stack ?? error.message) : String(error);
    api.logUiError(`${stack}\n${info.componentStack ?? ""}`).catch(() => {});
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="flex h-full min-h-0 flex-1 flex-col items-center justify-center gap-3 p-8 text-center">
        <XCircle className="size-8 text-hot" />
        <h2 className="text-base font-semibold">{t("Bu bölüm açılırken bir hata oluştu")}</h2>
        <p className="max-w-md text-[13px] leading-relaxed text-dim">
          {t("İzleme ve fan kontrolü arka planda çalışmaya devam eder. Hata, hata kaydına yazıldı; bildirirken bu dosyayı ekleyebilirsiniz.")}
        </p>
        <code className="selectable max-w-xl break-words text-xs text-faint">{error.message}</code>
        <div className="mt-2 flex gap-2">
          <Btn variant="primary" onClick={() => location.reload()}>
            {t("Yeniden yükle")}
          </Btn>
          <Btn onClick={() => void api.openLogFolder().catch(() => {})}>{t("Hata kaydını aç")}</Btn>
        </div>
      </div>
    );
  }
}
