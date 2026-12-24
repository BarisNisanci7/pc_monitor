import { useEffect, useState } from "react";
import { Wind } from "lucide-react";
import { api, events } from "../lib/api";
import { t } from "../lib/i18n";
import { call, useEvent } from "../lib/store";
import { Btn } from "./ui";

/** Seconds of turbo cooling to go; null = off. */
export function useTurbo(): number | null {
  const [left, setLeft] = useState<number | null>(null);
  useEffect(() => {
    api.getTurbo().then(setLeft).catch(() => {});
  }, []);
  useEvent(events.turbo, setLeft);
  return left;
}

/** Shown on every page while turbo cooling runs, wherever it was started. */
export function TurboBanner() {
  const left = useTurbo();
  if (left == null) return null;
  return (
    <div role="status" className="flex shrink-0 items-center gap-3 border-b border-accent/40 bg-accent/10 px-7 py-2.5 text-[13px]">
      <Wind className="size-4 shrink-0 text-accent" />
      <div className="min-w-0 flex-1">
        <span className="font-semibold text-text">{t("Turbo soğutma: bütün fanlar %100'de.")}</span>{" "}
        <span className="num text-dim">{t("{time} kaldı", { time: `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` })}</span>
      </div>
      <Btn small onClick={() => void call(api.toggleTurbo())}>
        {t("Durdur")}
      </Btn>
    </div>
  );
}
