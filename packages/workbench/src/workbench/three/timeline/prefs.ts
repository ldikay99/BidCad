/* How the person likes the timeline, remembered on this computer. */

import { createJSONStorage, persist } from "zustand/middleware";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../../engine/index.ts";
import { safeStorage } from "../../../state/ui.ts";

export const TIMELINE_STORAGE_KEY = "bidcad:timeline";
export const HEIGHT = { min: 150, max: 640, initial: 206 } as const;
/** The least height with curves or all the rows. */
export const TALL = 270;
/** Lines of the graph at once: more cannot be told apart. */
export const MAX_CHANNELS = 4;

export interface TimelinePrefs {
  open: boolean;
  /** It was closed: a strip under the 3D view brings it back. */
  strip: boolean;
  /** Only the player. */
  slim: boolean;
  /** CSS pixels. */
  height: number;
  /** Drags jump to seconds, keys and the playhead. */
  snap: boolean;
  /** Later keys go along. */
  ripple: boolean;
  show: "keys" | "curves";
  channels: readonly string[];
  /** The rows of the sun and the light are open. */
  light: boolean;
  /** The person knows that the line in the 3D view can be dragged. */
  knowsLine: boolean;
}

export const TIMELINE_DEFAULTS: TimelinePrefs = {
  open: false,
  strip: false,
  slim: false,
  height: HEIGHT.initial,
  snap: true,
  ripple: false,
  show: "keys",
  channels: ["speed", "z"],
  light: false,
  knowsLine: false,
};

export function clampHeight(v: number): number {
  return Number.isFinite(v) ? Math.min(HEIGHT.max, Math.max(HEIGHT.min, Math.round(v))) : HEIGHT.initial;
}

/** Keeps what is valid of what was stored. */
export function sanitizeTimeline(stored: unknown): Partial<TimelinePrefs> {
  if (typeof stored !== "object" || stored === null) return {};
  const data = stored as Record<string, unknown>;
  const out: Partial<TimelinePrefs> = {};
  for (const key of ["open", "strip", "slim", "snap", "ripple", "light", "knowsLine"] as const) {
    if (typeof data[key] === "boolean") out[key] = data[key];
  }
  if (typeof data.height === "number") out.height = clampHeight(data.height);
  if (data.show === "keys" || data.show === "curves") out.show = data.show;
  if (Array.isArray(data.channels)) {
    out.channels = data.channels.filter((c): c is string => typeof c === "string").slice(0, MAX_CHANNELS);
  }
  return out;
}

const all = new WeakMap<EngineSession, StoreApi<TimelinePrefs>>();

export function timelinePrefsOf(session: EngineSession): StoreApi<TimelinePrefs> {
  let store = all.get(session);
  if (store === undefined) {
    store = createStore<TimelinePrefs>()(
      persist((): TimelinePrefs => ({ ...TIMELINE_DEFAULTS }), {
        name: TIMELINE_STORAGE_KEY,
        version: 1,
        storage: createJSONStorage(() => safeStorage),
        merge: (stored, current) => ({ ...current, ...sanitizeTimeline(stored) }),
      }),
    );
    all.set(session, store);
  }
  return store;
}
