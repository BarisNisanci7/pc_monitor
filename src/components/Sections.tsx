import { useState } from "react";
import type { ReactNode } from "react";
import { cx } from "./ui";

export interface Section<I extends string> {
  id: I;
  label: string;
  icon: ReactNode;
  /** Shown beside the label, whichever section is open. */
  badge?: ReactNode;
  body: () => ReactNode;
}

/** The section open on a page, remembered for the next visit. */
export function useSection<I extends string>(key: string, first: I): [I, (id: I) => void] {
  const [chosen, setChosen] = useState<I>(() => {
    try {
      return (localStorage.getItem(key) as I | null) ?? first;
    } catch {
      return first;
    }
  });
  const choose = (id: I) => {
    setChosen(id);
    try {
      localStorage.setItem(key, id);
    } catch {
      /* ignore */
    }
  };
  return [chosen, choose];
}

/** A page split into sections: the list on the left, one section at a time beside it. */
export function Sections<I extends string>({ label, sections, chosen, onChoose }: { label: string; sections: Section<I>[]; chosen: I; onChoose: (id: I) => void }) {
  const section = sections.find((s) => s.id === chosen) ?? sections[0];
  return (
    <div className="flex min-h-0 flex-1 gap-7">
      <nav aria-label={label} className="flex w-48 shrink-0 flex-col gap-0.5 overflow-auto">
        {sections.map((s) => {
          const active = s === section;
          return (
            <button
              key={s.id}
              type="button"
              aria-current={active ? "true" : undefined}
              onClick={() => onChoose(s.id)}
              className={cx(
                "flex min-h-9 shrink-0 cursor-pointer items-center gap-2.5 rounded-lg px-3 py-1.5 text-left text-[13px] leading-tight transition-colors duration-150 [&>svg]:size-4 [&>svg]:shrink-0",
                active ? "bg-panel2 font-semibold text-text [&>svg]:text-accent" : "text-dim hover:bg-panel2/60 hover:text-text",
              )}
            >
              {s.icon}
              <span className="min-w-0 flex-1">{s.label}</span>
              {s.badge}
            </button>
          );
        })}
      </nav>
      {/* A new section starts at its top. */}
      <div key={section.id} className="min-w-0 flex-1 overflow-auto pr-2">
        <div className="flex max-w-3xl flex-col gap-6 pb-2">
          {/* The list on the left already shows which section this is. */}
          <h2 className="sr-only">{section.label}</h2>
          {section.body()}
        </div>
      </div>
    </div>
  );
}
