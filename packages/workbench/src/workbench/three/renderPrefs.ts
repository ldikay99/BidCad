/*
 * What the person chose for their pictures (shape, size, own sizes, quality, device, file type), remembered on
 * this computer, and what the frame in the 3D view needs to know while the Render palette is open.
 */

import { createJSONStorage, persist } from "zustand/middleware";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { safeStorage } from "../../state/ui.ts";
import { FILE_TYPES, type FileType } from "./fileTypes.ts";
import { DEFAULT_PATTERN, PATTERN_LIMIT } from "./pictureNames.ts";
import {
  inParts,
  MAX_SIDE,
  MIN_SIDE,
  pixels,
  type Quality,
  RESOLUTIONS,
  type Resolution,
  resolutionOf,
  resolutionValue,
  SHAPE_IDS,
  type ShapeId,
  type Size,
} from "./renderFormats.ts";

export const RENDER_STORAGE_KEY = "bidcad:render";
export const SAVED_SIZES_LIMIT = 40;
export const SIZE_NAME_LIMIT = 40;

/** Where pictures are made: `auto` is the graphics card when it can, the processor when it cannot. */
export const MAKE_WITH = ["auto", "card", "processor"] as const;
export type MakeWith = (typeof MAKE_WITH)[number];

export interface SavedSize extends Size {
  id: string;
  name: string;
}

/** An own size in pixels, or as large as it is printed. */
export const SIZE_UNITS = ["px", "cm", "in"] as const;
export type SizeUnit = (typeof SIZE_UNITS)[number];
export const MIN_DPI = 30;
export const MAX_DPI = 1200;

interface Remembered {
  shape: ShapeId;
  turned: boolean;
  /** `null`: what goes with the quality. */
  resolution: Resolution | null;
  custom: Size;
  saved: readonly SavedSize[];
  thirds: boolean;
  quality: Quality;
  device: MakeWith;
  denoise: boolean;
  hidden: boolean;
  fileType: FileType;
  /** Percent. */
  jpegQuality: number;
  webpQuality: number;
  /** Where only sky is seen the file is transparent (PNG and WebP). */
  transparent: boolean;
  /** The names of the files (`pictureNames.ts`). */
  names: string;
  /** What an own size is given in, and the dots per inch it is printed with. */
  unit: SizeUnit;
  dpi: number;
}

/** The picture the choices make: its pixels, and whether this computer makes it in parts. */
export function chosenPicture(
  s: Pick<Remembered, "shape" | "turned" | "custom" | "resolution" | "quality"> & { view: Size | null },
) {
  const resolution = resolutionOf(s, s.resolution, s.quality);
  const size = pixels(s, resolution);
  return { resolution, size, parts: inParts(size) };
}

/** The dots per inch the chosen picture is made for; `null`: it is for the screen. */
export function chosenDpi(
  s: Pick<Remembered, "shape" | "resolution" | "quality" | "unit" | "dpi" | "turned" | "custom"> & {
    view: Size | null;
  },
): number | null {
  if (s.shape === "custom") return s.unit === "px" ? null : s.dpi;
  const { resolution } = chosenPicture(s);
  return resolution.startsWith("d") ? resolutionValue(resolution) : null;
}

export interface RenderPrefs extends Remembered {
  /** The cameras ticked in the palette ("" is the current view); of this drawing only, not remembered. */
  cameras: readonly string[];
  /** The canvas of the 3D view in CSS pixels. */
  view: Size | null;
  choose(shape: ShapeId, turned?: boolean): void;
  turn(): void;
  setCustom(change: Partial<Size>): void;
  /** Saves the custom size under a name; an own size with the same name is replaced. */
  saveSize(name: string): void;
  /** Makes a saved size the chosen one. */
  applySize(id: string): void;
  renameSize(id: string, name: string): void;
  deleteSize(id: string): void;
}

const DEFAULTS: Remembered = {
  shape: "wide",
  turned: false,
  resolution: null,
  custom: { width: 1600, height: 900 },
  saved: [],
  thirds: false,
  quality: "draft",
  device: "auto",
  denoise: true,
  hidden: true,
  fileType: "png",
  jpegQuality: 90,
  webpQuality: 90,
  transparent: false,
  names: DEFAULT_PATTERN,
  unit: "px",
  dpi: 300,
};

const side = (value: unknown): number | null =>
  typeof value === "number" && Number.isInteger(value) && value >= MIN_SIDE && value <= MAX_SIDE
    ? value
    : null;

function size(value: unknown): Size | null {
  if (typeof value !== "object" || value === null) return null;
  const { width, height } = value as Record<string, unknown>;
  const w = side(width);
  const h = side(height);
  return w === null || h === null ? null : { width: w, height: h };
}

export function cleanName(name: string): string {
  return name.trim().replace(/\s+/g, " ").slice(0, SIZE_NAME_LIMIT);
}

function savedSizes(value: unknown): SavedSize[] {
  if (!Array.isArray(value)) return [];
  const out: SavedSize[] = [];
  for (const item of value.slice(0, SAVED_SIZES_LIMIT)) {
    const s = size(item);
    const { id, name } = (item ?? {}) as Record<string, unknown>;
    if (s === null || typeof id !== "string" || typeof name !== "string" || cleanName(name) === "") continue;
    if (out.some((o) => o.id === id)) continue;
    out.push({ id, name: cleanName(name), ...s });
  }
  return out;
}

const percent = (value: unknown): number | null =>
  typeof value === "number" && Number.isFinite(value) ? Math.min(100, Math.max(50, Math.round(value))) : null;

/** Keeps only valid values of the stored data; everything else falls back to the defaults. */
export function sanitizeRender(persisted: unknown): Partial<Remembered> {
  if (typeof persisted !== "object" || persisted === null) return {};
  const data = persisted as Record<string, unknown>;
  const out: Partial<Remembered> = {};
  const oneOf = <T extends string>(all: readonly T[], value: unknown): T | null =>
    all.find((v) => v === value) ?? null;
  const shape = oneOf(SHAPE_IDS, data.shape);
  if (shape !== null) out.shape = shape;
  const resolution = oneOf(RESOLUTIONS, data.resolution);
  if (resolution !== null) out.resolution = resolution;
  const custom = size(data.custom);
  if (custom !== null) out.custom = custom;
  if (data.saved !== undefined) out.saved = savedSizes(data.saved);
  const quality = oneOf(["draft", "good", "best"] as const, data.quality);
  if (quality !== null) out.quality = quality;
  const device = oneOf(MAKE_WITH, data.device);
  if (device !== null) out.device = device;
  for (const key of ["turned", "thirds", "denoise", "hidden", "transparent"] as const) {
    const value = data[key];
    if (typeof value === "boolean") out[key] = value;
  }
  const fileType = oneOf(FILE_TYPES, data.fileType);
  if (fileType !== null) out.fileType = fileType;
  const jpeg = percent(data.jpegQuality);
  if (jpeg !== null) out.jpegQuality = jpeg;
  const webp = percent(data.webpQuality);
  if (webp !== null) out.webpQuality = webp;
  if (typeof data.names === "string") out.names = data.names.slice(0, PATTERN_LIMIT);
  const unit = oneOf(SIZE_UNITS, data.unit);
  if (unit !== null) out.unit = unit;
  const { dpi } = data;
  if (typeof dpi === "number" && Number.isInteger(dpi) && dpi >= MIN_DPI && dpi <= MAX_DPI) out.dpi = dpi;
  return out;
}

export function createRenderPrefs(): StoreApi<RenderPrefs> {
  let serial = 0;
  return createStore<RenderPrefs>()(
    persist(
      (set) => ({
        ...DEFAULTS,
        cameras: [""],
        view: null,
        choose: (shape, turned = false) => set({ shape, turned }),
        turn: () =>
          set((s) =>
            s.shape === "custom"
              ? { custom: { width: s.custom.height, height: s.custom.width } }
              : { turned: !s.turned },
          ),
        setCustom: (change) => set((s) => ({ custom: { ...s.custom, ...change } })),
        saveSize: (name) =>
          set((s) => {
            const clean = cleanName(name);
            if (clean === "") return {};
            const old = s.saved.find((o) => o.name.toLowerCase() === clean.toLowerCase());
            const next: SavedSize = {
              id: old?.id ?? `${Date.now().toString(36)}-${++serial}`,
              name: clean,
              ...s.custom,
            };
            if (old !== undefined) return { saved: s.saved.map((o) => (o.id === old.id ? next : o)) };
            return s.saved.length >= SAVED_SIZES_LIMIT ? {} : { saved: [...s.saved, next] };
          }),
        applySize: (id) =>
          set((s) => {
            const found = s.saved.find((o) => o.id === id);
            return found === undefined
              ? {}
              : { shape: "custom", custom: { width: found.width, height: found.height } };
          }),
        renameSize: (id, name) =>
          set((s) => {
            const clean = cleanName(name);
            return clean === ""
              ? {}
              : { saved: s.saved.map((o) => (o.id === id ? { ...o, name: clean } : o)) };
          }),
        deleteSize: (id) => set((s) => ({ saved: s.saved.filter((o) => o.id !== id) })),
      }),
      {
        name: RENDER_STORAGE_KEY,
        version: 1,
        storage: createJSONStorage(() => safeStorage),
        partialize: (s): Remembered => ({
          shape: s.shape,
          turned: s.turned,
          resolution: s.resolution,
          custom: s.custom,
          saved: s.saved,
          thirds: s.thirds,
          quality: s.quality,
          device: s.device,
          denoise: s.denoise,
          hidden: s.hidden,
          fileType: s.fileType,
          jpegQuality: s.jpegQuality,
          webpQuality: s.webpQuality,
          transparent: s.transparent,
          names: s.names,
          unit: s.unit,
          dpi: s.dpi,
        }),
        migrate: (persisted) => ({ ...DEFAULTS, ...sanitizeRender(persisted) }),
        merge: (persisted, current) => ({ ...current, ...sanitizeRender(persisted) }),
      },
    ),
  );
}

const prefs = new WeakMap<EngineSession, StoreApi<RenderPrefs>>();

/** The picture choices of this workbench. */
export function renderPrefsOf(session: EngineSession): StoreApi<RenderPrefs> {
  let store = prefs.get(session);
  if (store === undefined) {
    store = createRenderPrefs();
    prefs.set(session, store);
  }
  return store;
}
