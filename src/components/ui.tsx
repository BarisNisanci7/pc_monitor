import { useEffect } from "react";
import type { ButtonHTMLAttributes, InputHTMLAttributes, ReactNode } from "react";
import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "lucide-react";
import { dismissToast, useToasts } from "../lib/store";
import { DASH } from "../lib/format";
import { t } from "../lib/i18n";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

/** True when the caller's className already sets this utility family (so the default must be dropped). */
const sets = (cls: string | undefined, re: RegExp) => !!cls && re.test(cls);
const HAS_PAD = /(^|\s)p-\d/;
const HAS_H = /(^|\s)h-\d/;

export function Card({
  title,
  icon,
  right,
  children,
  className,
  bodyClass,
}: {
  title?: ReactNode;
  icon?: ReactNode;
  right?: ReactNode;
  children?: ReactNode;
  className?: string;
  bodyClass?: string;
}) {
  return (
    <section className={cx("flex min-h-0 min-w-0 flex-col overflow-hidden rounded-xl border border-line bg-panel shadow-card", className)}>
      {(title || right) && (
        <header className="flex h-11 shrink-0 items-center gap-2.5 border-b border-line/70 px-4">
          {icon && <span className="flex size-6 shrink-0 items-center justify-center rounded-md bg-accent/10 text-accent [&>svg]:size-3.5">{icon}</span>}
          <h3 className="min-w-8 truncate text-[13px] font-semibold text-text">{title}</h3>
          <div className="ml-auto flex min-w-0 items-center gap-2">{right}</div>
        </header>
      )}
      <div className={cx("min-h-0 flex-1", !sets(bodyClass, HAS_PAD) && "p-4", bodyClass)}>{children}</div>
    </section>
  );
}

type BtnVariant = "default" | "primary" | "danger" | "ghost";

export function Btn({
  variant = "default",
  small,
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: BtnVariant; small?: boolean }) {
  const v: Record<BtnVariant, string> = {
    default: "border-line2 bg-panel2 text-text hover:border-faint hover:bg-line",
    primary: "border-transparent bg-accent font-semibold text-bg hover:brightness-110",
    danger: "border-hot/40 bg-hot/10 text-hot hover:bg-hot/20",
    ghost: "border-transparent text-dim hover:bg-panel2 hover:text-text",
  };
  return (
    <button
      type="button"
      {...rest}
      className={cx(
        "inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-lg border transition-[background-color,border-color,color,filter,transform] duration-150 active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40 disabled:active:scale-100 [&>svg]:size-4",
        small ? "h-7 px-2.5 text-xs [&>svg]:size-3.5" : "h-8 px-3 text-[13px]",
        v[variant],
        className,
      )}
    >
      {children}
    </button>
  );
}

export function Switch({ checked, onChange, disabled, className, label }: { checked: boolean; onChange: (v: boolean) => void; disabled?: boolean; className?: string; label?: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cx("relative h-5 w-9 shrink-0 rounded-full transition-colors duration-200", checked ? "bg-accent" : "bg-line2", !disabled && "cursor-pointer", className)}
    >
      <span className={cx("absolute left-0.5 top-0.5 size-4 rounded-full shadow transition-transform duration-200", checked ? "translate-x-4 bg-white" : "bg-dim")} />
    </button>
  );
}

export function Toggle({
  checked,
  onChange,
  label,
  hint,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label?: ReactNode;
  hint?: ReactNode;
  disabled?: boolean;
}) {
  return (
    <label className={cx("flex items-start gap-3 py-2", disabled ? "opacity-50" : "cursor-pointer")}>
      <Switch checked={checked} onChange={onChange} disabled={disabled} className="mt-px" />
      {(label || hint) && (
        <span className="min-w-0">
          {label && <span className="block text-[13px] text-text">{label}</span>}
          {hint && <span className="mt-0.5 block text-xs leading-snug text-dim">{hint}</span>}
        </span>
      )}
    </label>
  );
}

export function Select<V extends string>({
  value,
  onChange,
  options,
  className,
  disabled,
}: {
  value: V;
  onChange: (v: V) => void;
  options: { value: V; label: string }[];
  className?: string;
  disabled?: boolean;
}) {
  return (
    <select
      value={value}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value as V)}
      className={cx(
        "min-w-0 cursor-pointer rounded-lg border border-line2 bg-panel2 px-2 text-[13px] outline-none transition-colors hover:border-faint focus:border-accent/70 disabled:cursor-not-allowed disabled:opacity-50",
        !sets(className, HAS_H) && "h-8",
        className,
      )}
    >
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

export function Input({ className, ...rest }: InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      {...rest}
      className={cx(
        "selectable min-w-0 rounded-lg border border-line2 bg-panel2 px-2.5 text-[13px] outline-none transition-colors placeholder:text-faint hover:border-faint focus:border-accent/70",
        !sets(className, HAS_H) && "h-8",
        className,
      )}
    />
  );
}

export function Field({ label, hint, children }: { label: ReactNode; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4 py-2">
      <div className="min-w-0">
        <div className="text-[13px]">{label}</div>
        {hint && <div className="mt-0.5 text-xs leading-snug text-dim">{hint}</div>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

type Tone = "accent" | "warn" | "hot" | "ok" | "dim" | "blue";
const toneCls: Record<Tone, string> = {
  accent: "text-accent bg-accent/12",
  warn: "text-warn bg-warn/12",
  hot: "text-hot bg-hot/12",
  ok: "text-ok bg-ok/12",
  dim: "text-dim bg-line/80",
  blue: "text-accent2 bg-accent2/12",
};

export function Badge({ tone = "dim", children }: { tone?: Tone; children: ReactNode }) {
  return (
    <span className={cx("inline-flex h-5 shrink-0 items-center gap-1 rounded-full px-2 text-[11px] font-medium", toneCls[tone])}>
      {children}
    </span>
  );
}

/** A missing reading. At the size of a real one the dash looks like a bar that got stuck. */
export function NoValue() {
  return <span className="text-sm font-normal text-faint">{DASH}</span>;
}

export function Stat({
  label,
  value,
  unit,
  color,
  glow,
  big,
}: {
  label: ReactNode;
  value: ReactNode;
  unit?: string;
  color?: string;
  glow?: boolean;
  big?: boolean;
}) {
  return (
    <div className="min-w-0">
      <div className="truncate text-xs text-dim">{label}</div>
      <div
        className={cx("num truncate font-semibold leading-tight", big ? "text-[26px]" : "text-lg", glow && value !== DASH && "glow")}
        style={{ color, fontFamily: "var(--font-display)" }}
      >
        {value === DASH ? <NoValue /> : value}
        {unit && value !== DASH && <span className="ml-1 text-[0.5em] font-medium text-dim">{unit}</span>}
      </div>
    </div>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="px-4 py-8 text-center text-[13px] leading-relaxed text-dim">{children}</div>;
}

export function Notice({ tone = "warn", children }: { tone?: "warn" | "hot" | "accent"; children: ReactNode }) {
  const c = { warn: "border-warn/30 bg-warn/8 [&>svg]:text-warn", hot: "border-hot/30 bg-hot/8 [&>svg]:text-hot", accent: "border-accent/25 bg-accent/8 [&>svg]:text-accent" }[tone];
  const Icon = tone === "accent" ? Info : tone === "hot" ? XCircle : AlertTriangle;
  return (
    <div className={cx("flex gap-3 rounded-xl border px-4 py-3 text-[13px] leading-relaxed text-text/90", c)}>
      <Icon className="mt-0.5 size-4 shrink-0" />
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  );
}

export function Modal({ title, onClose, children, wide }: { title: ReactNode; onClose: () => void; children: ReactNode; wide?: boolean }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="fade-in fixed inset-0 z-40 flex items-center justify-center bg-black/60 p-6 backdrop-blur-sm" onMouseDown={onClose}>
      <div
        className={cx("pop-in flex max-h-full w-full flex-col overflow-hidden rounded-2xl border border-line2 bg-panel shadow-pop", wide ? "max-w-3xl" : "max-w-lg")}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <header className="flex h-12 shrink-0 items-center border-b border-line px-5">
          <h3 className="truncate text-sm font-semibold">{title}</h3>
          <Btn variant="ghost" small className="-mr-2 ml-auto" onClick={onClose} title={t("Kapat (Esc)")}>
            <X />
          </Btn>
        </header>
        <div className="min-h-0 overflow-auto p-5">{children}</div>
      </div>
    </div>
  );
}

export function Toasts() {
  const toasts = useToasts();
  return (
    <div className="pointer-events-none fixed bottom-4 right-4 z-50 flex w-88 flex-col gap-2">
      {toasts.map((t) => {
        const Icon = t.kind === "error" ? XCircle : t.kind === "ok" ? CheckCircle2 : Info;
        return (
          <div
            key={t.id}
            onClick={() => dismissToast(t.id)}
            className={cx(
              "pop-in selectable pointer-events-auto flex cursor-pointer gap-2.5 rounded-xl border bg-panel2 px-3.5 py-3 text-[13px] leading-snug shadow-pop",
              t.kind === "error" ? "border-hot/40" : t.kind === "ok" ? "border-ok/30" : "border-line2",
            )}
          >
            <Icon className={cx("mt-px size-4 shrink-0", t.kind === "error" ? "text-hot" : t.kind === "ok" ? "text-ok" : "text-accent2")} />
            <span className="min-w-0 flex-1">{t.text}</span>
          </div>
        );
      })}
    </div>
  );
}

export function PageHeader({ title, sub, right }: { title: string; sub?: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-5 flex shrink-0 flex-wrap items-center gap-x-4 gap-y-3">
      <div className="min-w-0 flex-[1_1_12rem]">
        <h1 className="text-[22px] font-semibold leading-tight tracking-tight">{title}</h1>
        {sub && <div className="mt-0.5 truncate text-[13px] text-dim">{sub}</div>}
      </div>
      <div className="ml-auto flex shrink-0 items-center gap-2">{right}</div>
    </div>
  );
}

export function Segmented<V extends string>({
  value,
  onChange,
  options,
}: {
  value: V;
  onChange: (v: V) => void;
  options: { value: V; label: string }[];
}) {
  return (
    <div className="inline-flex gap-0.5 rounded-lg border border-line bg-bg/60 p-0.5">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          onClick={() => onChange(o.value)}
          className={cx(
            "h-7 cursor-pointer rounded-md px-3 text-xs transition-colors duration-150",
            value === o.value ? "bg-accent/15 font-semibold text-accent" : "text-dim hover:bg-panel2 hover:text-text",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
