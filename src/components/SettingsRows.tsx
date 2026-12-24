import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { t } from "../lib/i18n";
import { Input, Switch, cx } from "./ui";

/** One topic on the Settings page: a box of rows whose controls all sit on the right edge. */
export function Group({ title, note, right, children }: { title?: ReactNode; note?: ReactNode; right?: ReactNode; children: ReactNode }) {
  return (
    <section>
      {(title || right) && (
        <div className="mb-2 flex min-h-5 items-center gap-3 px-1">
          <h3 className="text-[13px] font-semibold">{title}</h3>
          {right && <div className="ml-auto">{right}</div>}
        </div>
      )}
      <div className="divide-y divide-line/70 rounded-xl border border-line bg-panel shadow-card">{children}</div>
      {note && <p className="mt-2 px-1 text-xs leading-snug text-dim">{note}</p>}
    </section>
  );
}

const ROW = "flex min-h-13 items-center gap-6 px-4 py-3";

function Words({ label, hint }: { label: ReactNode; hint?: ReactNode }) {
  return (
    <span className="min-w-0 flex-1">
      <span className="block text-[13px] text-text">{label}</span>
      {hint && <span className="mt-0.5 block text-xs leading-snug text-dim">{hint}</span>}
    </span>
  );
}

export function Row({ label, hint, children }: { label: ReactNode; hint?: ReactNode; children?: ReactNode }) {
  return (
    <div className={ROW}>
      <Words label={label} hint={hint} />
      {children && <div className="flex shrink-0 items-center gap-2">{children}</div>}
    </div>
  );
}

/** A fact rather than a setting: its name on the left, its value on the right edge. */
export function InfoRow({ label, children }: { label: ReactNode; children?: ReactNode }) {
  return (
    <div className="flex min-h-11 items-center justify-between gap-6 px-4 py-2.5 text-[13px]">
      <span className="shrink-0 text-dim">{label}</span>
      <span className="selectable min-w-0 break-words text-right">{children || "—"}</span>
    </div>
  );
}

export function SwitchRow({ checked, onChange, label, hint, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: ReactNode; hint?: ReactNode; disabled?: boolean }) {
  return (
    <label className={cx(ROW, disabled ? "opacity-50" : "cursor-pointer")}>
      <Words label={label} hint={hint} />
      <Switch checked={checked} onChange={onChange} disabled={disabled} />
    </label>
  );
}

/** Saved on blur or Enter; `fix` turns whatever was typed into an accepted value. */
export function NumberRow({ value, min, max, unit, zeroOff, label, hint, fix, onCommit }: { value: number; min: number; max: number; unit: string; zeroOff?: boolean; label: string; hint?: ReactNode; fix: (n: number) => number; onCommit: (n: number) => void }) {
  const [raw, setRaw] = useState(String(value));
  useEffect(() => setRaw(String(value)), [value]);
  const commit = () => {
    const n = fix(Math.round(Number(raw) || 0));
    setRaw(String(n));
    if (n !== value) onCommit(n);
  };
  return (
    <Row label={label} hint={hint}>
      {zeroOff && value === 0 && <span className="text-xs text-dim">{t("Kapalı")}</span>}
      <Input type="number" min={min} max={max} aria-label={`${label} (${unit})`} className="num w-20 text-right" value={raw} onChange={(e) => setRaw(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && commit()} />
      <span className="w-6 text-xs text-dim">{unit}</span>
    </Row>
  );
}
