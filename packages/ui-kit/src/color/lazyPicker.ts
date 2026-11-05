import { lazy } from "react";

type PickerModule = typeof import("./ColorPicker.tsx");

let loading: Promise<PickerModule> | null = null;

/** Loads the picker's code once; every caller shares the same request. */
export function loadColorPicker(): Promise<PickerModule> {
  loading ??= import("./ColorPicker.tsx").catch((error: unknown) => {
    // A failed chunk request must be retried by the next open instead of being cached for good.
    loading = null;
    throw error;
  });
  return loading;
}

/** Starts loading the picker without waiting for it (hover, focus, idle time). Never throws. */
export function preloadColorPicker(): void {
  loadColorPicker().catch(() => undefined);
}

/** The picker as a lazily loaded component: its code is not part of the first download. */
export const LazyColorPicker = lazy(() => loadColorPicker().then((m) => ({ default: m.ColorPicker })));

/** How long after the first swatch appeared the browser is asked to load the picker in idle time. */
const IDLE_PRELOAD_DELAY_MS = 1500;
let idleScheduled = false;

/**
 * Loads the picker once the page has been quiet for a moment, so that the first swatch a person clicks opens
 * at once. Called by every swatch; only the first call schedules anything, and the delay keeps it away from
 * the engine's start-up.
 */
export function preloadColorPickerWhenIdle(): void {
  if (idleScheduled || typeof window === "undefined") return;
  idleScheduled = true;
  const run = () => {
    if (typeof window.requestIdleCallback === "function") {
      window.requestIdleCallback(preloadColorPicker, { timeout: 5000 });
    } else {
      preloadColorPicker();
    }
  };
  window.setTimeout(run, IDLE_PRELOAD_DELAY_MS);
}
