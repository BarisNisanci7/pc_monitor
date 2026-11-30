import { useEffect, useRef } from "react";
import { api } from "../lib/api";
import { useLatest, useSettings, useTelemetry } from "../lib/store";
import { Osd } from "./Osd";

/** Content of the transparent, click-through OSD window (`#/overlay`). */
export function OverlayWindow() {
  const [settings] = useSettings();
  const history = useTelemetry();
  const sample = useLatest();
  const box = useRef<HTMLDivElement>(null);

  // index.css paints a solid page background; the overlay must be see-through.
  useEffect(() => {
    for (const el of [document.documentElement, document.body, document.getElementById("root")]) {
      if (!el) continue;
      el.style.background = "transparent";
      el.style.overflow = "hidden";
      el.style.margin = "0";
    }
  }, []);

  // Report the content size so the native window can hug it.
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let last = "";
    let timer: ReturnType<typeof setTimeout> | null = null;
    const report = () => {
      const r = el.getBoundingClientRect();
      const w = Math.ceil(r.width);
      const h = Math.ceil(r.height);
      const key = `${w}x${h}`;
      if (key === last || w <= 0 || h <= 0) return;
      last = key;
      api.overlayResize(w, h).catch(() => {});
    };
    const ro = new ResizeObserver(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(report, 100);
    });
    ro.observe(el);
    report();
    return () => {
      ro.disconnect();
      if (timer) clearTimeout(timer);
    };
  }, [settings != null]);

  if (!settings?.overlay) return null;
  return (
    <div ref={box} style={{ position: "fixed", left: 0, top: 0, width: "max-content", margin: 0 }}>
      <Osd config={settings.overlay} sample={sample} history={history} />
    </div>
  );
}
