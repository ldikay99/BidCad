/* What the person chose for the videos of tours, remembered on this computer. */

import type { VideoPicture, VideoQuality } from "@bidcad/engine-client";
import { createJSONStorage, persist } from "zustand/middleware";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { safeStorage } from "../../state/ui.ts";
import {
  isPaper,
  pixels,
  type Quality,
  RESOLUTIONS,
  type Resolution,
  resolutionOf,
  resolutionsFor,
  SHAPE_IDS,
  type ShapeId,
  type Size,
} from "./renderFormats.ts";
import { MAKE_WITH, type MakeWith } from "./renderPrefs.ts";

export const TOUR_STORAGE_KEY = "bidcad:tour-video";
export const FPS = [24, 30, 60] as const;
export type Fps = (typeof FPS)[number];
/** Motion blur: none, a little, that of a film camera, much. */
export const SHUTTERS = [0, 0.25, 0.5, 1] as const;
export type Shutter = (typeof SHUTTERS)[number];
/** The largest side browsers encode. */
export const MAX_VIDEO_SIDE = 8192;

interface Remembered {
  picture: VideoPicture;
  shape: ShapeId;
  turned: boolean;
  resolution: Resolution;
  fps: Fps;
  quality: VideoQuality;
  /** Of realistic images. */
  detail: Quality;
  device: MakeWith;
  /** How much of the time of an image the shutter is open. */
  shutter: Shutter;
  /** What the last video of the 3D view took here: milliseconds for a million pixels of one image. */
  pace: number | null;
}

export interface TourPrefs extends Remembered {
  /** The tour the palette shows; of this drawing only, not remembered. */
  tour: string | null;
}

/** The defaults of a video: 1920 by 1080, 30 images a second. */
export const TOUR_DEFAULTS: Remembered = {
  picture: "view",
  shape: "wide",
  turned: false,
  resolution: "s1080",
  fps: 30,
  quality: "good",
  detail: "draft",
  device: "auto",
  shutter: 0.5,
  pace: null,
};

export function sanitizeTour(persisted: unknown): Partial<Remembered> {
  if (typeof persisted !== "object" || persisted === null) return {};
  const data = persisted as Record<string, unknown>;
  const out: Partial<Remembered> = {};
  const pick = <K extends keyof Remembered>(key: K, all: readonly Remembered[K][]) => {
    const found = all.find((v) => v === data[key]);
    if (found !== undefined) out[key] = found;
  };
  pick("picture", ["view", "realistic"]);
  pick("shape", SHAPE_IDS);
  pick("turned", [true, false]);
  pick("resolution", RESOLUTIONS);
  pick("fps", FPS);
  pick("quality", ["small", "good", "best"]);
  pick("detail", ["draft", "good", "best"]);
  pick("device", MAKE_WITH);
  pick("shutter", SHUTTERS);
  if (typeof data.pace === "number" && data.pace > 0 && Number.isFinite(data.pace)) out.pace = data.pace;
  return out;
}

/**
 * The pixels of the video: the shapes and sizes of the pictures, with even sides, as codecs want them.
 * `custom` and `view` come from the picture choices.
 */
export function videoSize(
  s: Pick<Remembered, "shape" | "turned" | "resolution">,
  custom: Size,
  view: Size | null,
): { size: Size; resolution: Resolution; fits: boolean } {
  const choice = { shape: s.shape, turned: s.turned, custom, view };
  // Paper has dots an inch; whoever comes from a screen size gets the usual ones.
  const offered = resolutionsFor(s.shape).includes(s.resolution);
  const resolution = offered
    ? s.resolution
    : resolutionOf(choice, isPaper(s.shape) ? "d150" : "s1080", "best");
  const exact = pixels(choice, resolution);
  const even = (v: number) => Math.max(16, Math.round(v / 2) * 2);
  const size = { width: even(exact.width), height: even(exact.height) };
  return { size, resolution, fits: Math.max(size.width, size.height) <= MAX_VIDEO_SIDE };
}

function createTourPrefs(): StoreApi<TourPrefs> {
  return createStore<TourPrefs>()(
    persist((): TourPrefs => ({ ...TOUR_DEFAULTS, tour: null }), {
      name: TOUR_STORAGE_KEY,
      version: 1,
      storage: createJSONStorage(() => safeStorage),
      partialize: ({ tour: _, ...rest }): Remembered => rest,
      migrate: (persisted) => ({ ...TOUR_DEFAULTS, ...sanitizeTour(persisted) }),
      merge: (persisted, current) => ({ ...current, ...sanitizeTour(persisted) }),
    }),
  );
}

const prefs = new WeakMap<EngineSession, StoreApi<TourPrefs>>();

export function tourPrefsOf(session: EngineSession): StoreApi<TourPrefs> {
  let store = prefs.get(session);
  if (store === undefined) {
    store = createTourPrefs();
    prefs.set(session, store);
  }
  return store;
}
