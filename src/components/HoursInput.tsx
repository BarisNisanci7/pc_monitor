import { useEffect, useState } from "react";
import { t } from "../lib/i18n";
import { Input } from "./ui";

const HHMM = /^([01]?\d|2[0-3]):[0-5]\d$/;

/** "from to" in HH:MM, saved on blur or Enter; unusable or equal times go back to the saved ones. */
export function HoursInput({ from, to, disabled, onChange }: { from: string; to: string; disabled?: boolean; onChange: (from: string, to: string) => void }) {
  const [a, setA] = useState(from);
  const [b, setB] = useState(to);
  useEffect(() => {
    setA(from);
    setB(to);
  }, [from, to]);

  const commit = () => {
    const [x, y] = [a, b].map((v) => v.trim().padStart(5, "0"));
    const ok = HHMM.test(x) && HHMM.test(y) && x !== y;
    setA(ok ? x : from);
    setB(ok ? y : to);
    if (ok && (x !== from || y !== to)) onChange(x, y);
  };
  const input = (label: string, value: string, set: (v: string) => void) => (
    <Input
      className="num w-20 text-center"
      aria-label={label}
      value={value}
      maxLength={5}
      placeholder={t("SS:DD")}
      disabled={disabled}
      onChange={(e) => set(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => e.key === "Enter" && commit()}
    />
  );
  return (
    <>
      {input(t("Başlangıç saati"), a, setA)}
      <span>{t("ile")}</span>
      {input(t("Bitiş saati"), b, setB)}
      <span>{t("arası")}</span>
    </>
  );
}
