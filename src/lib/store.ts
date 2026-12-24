import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { api, errText, events } from "./api";
import { t } from "./i18n";
import type { HardwareProfile, Settings, TelemetrySample, UpdateInfo } from "./types";

function createStore<T>(initial: T) {
  let value = initial;
  const listeners = new Set<() => void>();
  return {
    get: () => value,
    set(next: T) {
      value = next;
      listeners.forEach((l) => l());
    },
    sub(l: () => void) {
      listeners.add(l);
      return () => {
        listeners.delete(l);
      };
    },
  };
}

function useStore<T>(store: { get: () => T; sub: (l: () => void) => () => void }): T {
  return useSyncExternalStore(store.sub, store.get, store.get);
}

// ---------- toasts ----------

export interface Toast {
  id: number;
  kind: "error" | "ok" | "info";
  text: string;
}

const toastStore = createStore<Toast[]>([]);
let toastSeq = 1;

export function toast(text: string, kind: Toast["kind"] = "info") {
  const id = toastSeq++;
  toastStore.set([...toastStore.get().slice(-4), { id, kind, text }]);
  setTimeout(() => dismissToast(id), kind === "error" ? 7000 : 3500);
}

export function dismissToast(id: number) {
  toastStore.set(toastStore.get().filter((t) => t.id !== id));
}

export const useToasts = () => useStore(toastStore);

/** Awaits a backend call; on failure shows a toast and resolves to undefined. */
export async function call<T>(p: Promise<T>, okText?: string): Promise<T | undefined> {
  try {
    const r = await p;
    if (okText) toast(okText, "ok");
    return r;
  } catch (e) {
    toast(errText(e), "error");
    return undefined;
  }
}

// ---------- telemetry ----------

export const HISTORY = 300;
const telemetryStore = createStore<TelemetrySample[]>([]);
let telemetryStarted = false;

export function initTelemetry() {
  if (telemetryStarted) return;
  telemetryStarted = true;
  api
    .getHistory()
    .then((h) => {
      if (Array.isArray(h)) {
        const merged = [...h, ...telemetryStore.get()].sort((a, b) => a.t - b.t);
        telemetryStore.set(merged.slice(-HISTORY));
      }
    })
    .catch(() => {});
  events
    .telemetry((s) => {
      const cur = telemetryStore.get();
      const next = cur.length >= HISTORY ? cur.slice(cur.length - HISTORY + 1) : cur.slice();
      next.push(s);
      telemetryStore.set(next);
    })
    .catch(() => {});
}

export const useTelemetry = () => useStore(telemetryStore);

export function useLatest(): TelemetrySample | null {
  const s = useTelemetry();
  return s.length ? s[s.length - 1] : null;
}

// ---------- hardware ----------

const hwStore = createStore<HardwareProfile | null>(null);
let hwStarted = false;

export function useHardware(): HardwareProfile | null {
  useEffect(() => {
    if (hwStarted) return;
    hwStarted = true;
    api
      .getHardware()
      .then((h) => hwStore.set(h))
      .catch(() => {
        hwStarted = false;
      });
  }, []);
  return useStore(hwStore);
}

// ---------- settings ----------

const settingsStore = createStore<Settings | null>(null);
let settingsStarted = false;

export function useSettings(): [Settings | null, (patch: Partial<Settings>) => void] {
  useEffect(() => {
    if (settingsStarted) return;
    settingsStarted = true;
    api
      .getSettings()
      .then((s) => settingsStore.set(s))
      .catch((e) => {
        settingsStarted = false;
        toast(t("Ayarlar yüklenemedi:") + " " + errText(e), "error");
      });
    // tray menu / backend-side changes (fan preset, RGB) replace the local copy
    events.settings((s) => settingsStore.set(s)).catch(() => {});
  }, []);
  const s = useStore(settingsStore);
  const update = useCallback((patch: Partial<Settings>) => {
    const cur = settingsStore.get();
    if (!cur) return;
    const next = { ...cur, ...patch };
    settingsStore.set(next);
    api.saveSettings(next).catch((e) => {
      settingsStore.set(cur);
      toast(t("Ayarlar kaydedilemedi:") + " " + errText(e), "error");
    });
  }, []);
  return [s, update];
}

/** Re-reads settings from the backend (after commands that change them server-side). */
export async function reloadSettings(): Promise<void> {
  try {
    settingsStore.set(await api.getSettings());
  } catch {
    /* keep current */
  }
}

/** Patches the local copy only (the backend already stored the change). */
export function patchSettingsLocal(patch: Partial<Settings>) {
  const cur = settingsStore.get();
  if (cur) settingsStore.set({ ...cur, ...patch });
}

// ---------- polling helper ----------

/** Calls fn now and every `ms`; failures keep the previous data and are reported via `error`. */
export function usePoll<T>(
  fn: () => Promise<T>,
  ms: number | null,
  deps: unknown[] = [],
): { data: T | null; error: string | null; refresh: () => Promise<void>; setData: (d: T | null) => void } {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const fnRef = useRef(fn);
  fnRef.current = fn;
  const alive = useRef(true);

  const refresh = useCallback(async () => {
    try {
      const r = await fnRef.current();
      if (alive.current) {
        setData(r);
        setError(null);
      }
    } catch (e) {
      if (alive.current) setError(errText(e));
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    setData(null);
    void refresh();
    const id = ms ? setInterval(() => void refresh(), ms) : null;
    return () => {
      alive.current = false;
      if (id) clearInterval(id);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ms, refresh, ...deps]);

  return { data, error, refresh, setData };
}

/** Subscribes to a Tauri event for the lifetime of the component. */
export function useEvent<T>(subscribe: (cb: (v: T) => void) => Promise<() => void>, cb: (v: T) => void) {
  const cbRef = useRef(cb);
  cbRef.current = cb;
  useEffect(() => {
    let un: (() => void) | null = null;
    let dead = false;
    subscribe((v) => cbRef.current(v))
      .then((u) => {
        if (dead) u();
        else un = u;
      })
      .catch(() => {});
    return () => {
      dead = true;
      if (un) un();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}

// ---------- update check ----------

export interface UpdateState {
  info: UpdateInfo | null;
  checking: boolean;
  /** Result of the last manual check, for the settings page. */
  lastResult: "none" | "upToDate" | "found" | "error";
  error: string | null;
  /** Hidden for this run ("Sonra"). */
  dismissed: boolean;
  /** Percent downloaded while a new version is being installed. */
  installing: number | null;
}

const updateStore = createStore<UpdateState>({ info: null, checking: false, lastResult: "none", error: null, dismissed: false, installing: null });
export const useUpdate = () => useStore(updateStore);

export async function checkForUpdate(): Promise<void> {
  const cur = updateStore.get();
  if (cur.checking) return;
  updateStore.set({ ...cur, checking: true, error: null });
  try {
    const info = await api.checkUpdate();
    updateStore.set({ ...updateStore.get(), info, checking: false, lastResult: info ? "found" : "upToDate" });
  } catch (e) {
    updateStore.set({ ...updateStore.get(), checking: false, lastResult: "error", error: errText(e) });
  }
}

/** Ends with the app closing for the installer; comes back here only when something went wrong. */
export async function installUpdate(): Promise<void> {
  if (updateStore.get().installing !== null) return;
  const progress = (n: number | null) => updateStore.set({ ...updateStore.get(), installing: n });
  progress(0);
  const off = await events.updateProgress(progress);
  try {
    await api.installUpdate();
  } catch (e) {
    toast(errText(e), "error");
    progress(null);
  } finally {
    off();
  }
}

export function dismissUpdate() {
  updateStore.set({ ...updateStore.get(), dismissed: true });
}
