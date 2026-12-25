/* What the person chose for the videos of tours, remembered on this computer. */

import { type Container, VIDEO_STEPS, type VideoQuality, type VideoStep } from "@bidcad/engine-client";
import { createJSONStorage, persist } from "zustand/middleware";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { safeStorage } from "../../state/ui.ts";
import {
  isPaper,
  pixels,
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
export const CONTAINERS: readonly Container[] = ["mp4", "webm"];
/** The largest side browsers encode. */
export const MAX_VIDEO_SIDE = 8192;

export type Pace = Partial<Record<VideoStep, number>>;

interface Remembered {
  /** How much the images have: the steps of `model3d.tour.video`. */
  step: VideoStep;
  shape: ShapeId;
  turned: boolean;
  /** `null`: the usual one of the step. */
  resolution: Resolution | null;
  fps: Fps;
  quality: VideoQuality;
  /** The kind of file. */
  container: Container;
  device: MakeWith;
  /** How much of the time of an image the shutter is open; `null`: as the step has it. */
  shutter: Shutter | null;
  /** What images of each step took here: milliseconds for each of their `workOf`. */
  pace: Pace;
  /** What a video of each step takes here before its images come at that pace, once, ms. */
  starts: Pace;
}

export interface TourPrefs extends Remembered {
  /** The tour the palette shows; of this drawing only, not remembered. */
  tour: string | null;
}

/** The defaults of a video: 1920 by 1080, 30 images a second. */
export const TOUR_DEFAULTS: Remembered = {
  step: "fast",
  shape: "wide",
  turned: false,
  resolution: null,
  fps: 30,
  quality: "good",
  container: "mp4",
  device: "auto",
  shutter: null,
  pace: {},
  starts: {},
};

export function sanitizeTour(persisted: unknown): Partial<Remembered> {
  if (typeof persisted !== "object" || persisted === null) return {};
  const data = persisted as Record<string, unknown>;
  const out: Partial<Remembered> = {};
  const pick = <K extends keyof Remembered>(key: K, all: readonly Remembered[K][]) => {
    const found = all.find((v) => v === data[key]);
    if (found !== undefined) out[key] = found;
  };
  pick("step", VIDEO_STEPS);
  // What earlier versions kept.
  if (out.step === undefined && data.picture === "realistic") out.step = "realistic";
  pick("shape", SHAPE_IDS);
  pick("turned", [true, false]);
  pick("resolution", RESOLUTIONS);
  pick("fps", FPS);
  pick("quality", ["small", "good", "best"]);
  pick("container", CONTAINERS);
  pick("device", MAKE_WITH);
  pick("shutter", SHUTTERS);
  for (const key of ["pace", "starts"] as const) {
    if (typeof data[key] !== "object" || data[key] === null) continue;
    const known = data[key] as Record<string, unknown>;
    const kept: Pace = {};
    for (const step of VIDEO_STEPS) {
      const v = known[step];
      if (typeof v === "number" && v > 0 && Number.isFinite(v)) kept[step] = v;
    }
    out[key] = kept;
  }
  return out;
}

/** What an earlier version kept. Its time of realistic images was for each of their samples: it says nothing now. */
export function migrateTour(persisted: unknown): Remembered {
  const kept = sanitizeTour(persisted);
  const { realistic: _, ...pace } = kept.pace ?? {};
  return { ...TOUR_DEFAULTS, ...kept, pace };
}

/** What a video has when nobody chooses: to see the way of the camera less is enough. */
export function usualResolution(step: VideoStep): Resolution {
  return step === "draft" ? "s720" : "s1080";
}

/** The work in an image of `size`: millions of pixels. */
export function workOf(size: Size): number {
  return (size.width * size.height) / 1e6;
}

/** How long `frames` images take on this computer, ms; `null` when none of their step was made here. */
export function timeOf(
  known: Pick<Remembered, "pace" | "starts">,
  step: VideoStep,
  frames: number,
  work: number,
): number | null {
  const each = known.pace[step];
  return each === undefined ? null : (known.starts[step] ?? 0) + each * frames * work;
}

/**
 * The pixels of the video: the shapes and sizes of the pictures, with even sides, as codecs want them.
 * `custom` and `view` come from the picture choices.
 */
export function videoSize(
  s: Pick<Remembered, "shape" | "turned"> & { resolution: Resolution },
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
      version: 2,
      storage: createJSONStorage(() => safeStorage),
      partialize: ({ tour: _, ...rest }): Remembered => rest,
      migrate: migrateTour,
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
