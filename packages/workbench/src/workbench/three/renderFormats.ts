/*
 * Shapes and sizes of a rendered picture, and how a picture of one shape falls on the 3D view.
 *
 * The path tracer keeps the horizontal field of view of the camera and takes the vertical one from the
 * shape of the picture, with square pixels. For the current view that camera is the view itself, so the
 * picture is exactly as wide as the view; a picture wider than the view in proportion holds a middle
 * band of it, a taller one holds everything across plus more above and below what the view shows.
 */

import { Render3dError, renderSize } from "@bidcad/engine-client";

export interface Size {
  width: number;
  height: number;
}

/** The shapes the person chooses from; "vertical" 9:16 is `wide` turned round. */
export type ShapeId =
  | "wide"
  | "portrait"
  | "square"
  | "classic"
  | "photo"
  | "cinema"
  | "a4"
  | "a3"
  | "letter"
  | "screen"
  | "custom";

export const SHAPE_IDS: readonly ShapeId[] = [
  "wide",
  "portrait",
  "square",
  "classic",
  "photo",
  "cinema",
  "a4",
  "a3",
  "letter",
  "screen",
  "custom",
];

/** Width over height of the shapes that are a plain proportion, as they are before turning. */
const RATIOS = {
  wide: [16, 9],
  portrait: [4, 5],
  square: [1, 1],
  classic: [4, 3],
  photo: [3, 2],
  cinema: [21, 9],
} as const;

/** Paper sizes in millimetres, lying down. */
export const PAPER = {
  a4: [297, 210],
  a3: [420, 297],
  letter: [279.4, 215.9],
} as const;

export type PaperId = keyof typeof PAPER;

export function isPaper(shape: ShapeId): shape is PaperId {
  return Object.hasOwn(PAPER, shape);
}

/** Whether turning the shape round changes it. */
export function canTurn(shape: ShapeId): boolean {
  return shape !== "square" && shape !== "screen";
}

/** What the shape needs to know besides its name. */
export interface ShapeChoice {
  shape: ShapeId;
  turned: boolean;
  custom: Size;
  /** The canvas of the 3D view in CSS pixels, or `null` while it is not known. */
  view: Size | null;
}

/** The two sides the shape is made of (their proportion, not pixels). */
export function proportion({ shape, turned, custom, view }: ShapeChoice): Size {
  if (shape === "custom") return custom;
  if (shape === "screen") {
    return view !== null && view.width > 0 && view.height > 0 ? view : { width: 16, height: 9 };
  }
  const [a, b] = isPaper(shape) ? PAPER[shape] : RATIOS[shape];
  return turned && canTurn(shape) ? { width: b, height: a } : { width: a, height: b };
}

export const SIDES = [360, 720, 1080, 1440, 2160] as const;
export const DPIS = [72, 150, 200, 300] as const;

/** A size by the pixels of the short side (`s1080`) or, on paper, by dots per inch (`d150`). */
export type Resolution = `s${(typeof SIDES)[number]}` | `d${(typeof DPIS)[number]}`;

export const RESOLUTIONS: readonly Resolution[] = [
  ...SIDES.map((s): Resolution => `s${s}`),
  ...DPIS.map((d): Resolution => `d${d}`),
];

export function resolutionValue(resolution: Resolution): number {
  return Number(resolution.slice(1));
}

/** The pixels of a shape at a resolution. */
export function pixels(choice: ShapeChoice, resolution: Resolution): Size {
  const { shape, custom } = choice;
  if (shape === "custom") return custom;
  const { width, height } = proportion(choice);
  const value = resolutionValue(resolution);
  if (resolution.startsWith("d") && isPaper(shape)) {
    // The proportion of paper is its size in millimetres.
    return { width: Math.round((width / 25.4) * value), height: Math.round((height / 25.4) * value) };
  }
  return width >= height
    ? { width: Math.round((value * width) / height), height: value }
    : { width: value, height: Math.round((value * height) / width) };
}

export type Quality = "draft" | "good" | "best";

const QUALITY_SIDE: Readonly<Record<Quality, Resolution>> = { draft: "s360", good: "s720", best: "s1080" };
const QUALITY_DPI: Readonly<Record<Quality, Resolution>> = { draft: "d72", good: "d150", best: "d300" };

/** The resolutions a shape offers. */
export function resolutionsFor(shape: ShapeId): readonly Resolution[] {
  return isPaper(shape) ? RESOLUTIONS : SIDES.map((s): Resolution => `s${s}`);
}

/**
 * The resolution in force: what the person picked, if the shape offers it, else what goes with the
 * quality (the largest of them that fits this computer, on paper).
 */
export function resolutionOf(choice: ShapeChoice, picked: Resolution | null, quality: Quality): Resolution {
  if (picked !== null && resolutionsFor(choice.shape).includes(picked)) return picked;
  if (!isPaper(choice.shape)) return QUALITY_SIDE[quality];
  const wanted = QUALITY_DPI[quality];
  return fits(pixels(choice, wanted)) ? wanted : "d200";
}

export const MIN_SIDE = 16;
export const MAX_SIDE = 16_384;

/** Whether this computer can render a picture of this size (the path tracer's own limits). */
export function fits(size: Size, memory?: number): boolean {
  try {
    renderSize(size, size, memory);
    return true;
  } catch (e) {
    if (e instanceof Render3dError) return false;
    throw e;
  }
}

/** The largest picture of the same shape that fits this computer. */
export function largestFit(size: Size, memory?: number): Size {
  if (fits(size, memory)) return size;
  const at = (k: number): Size => ({
    width: Math.max(1, Math.floor(size.width * k)),
    height: Math.max(1, Math.floor(size.height * k)),
  });
  let low = 0;
  let high = 1;
  // 30 halvings are finer than one pixel of the longest side.
  for (let i = 0; i < 30; i++) {
    const middle = (low + high) / 2;
    if (fits(at(middle), memory)) low = middle;
    else high = middle;
  }
  return at(low);
}

/** How the picture's height compares with the view's, when the picture is as wide as the view. */
export function heightOverView(picture: Size, view: Size): number {
  return (picture.height * view.width) / (picture.width * view.height);
}

/** Whether the picture holds more above and below than the view shows (by more than a sliver). */
export function tallerThanView(picture: Size, view: Size): boolean {
  return heightOverView(picture, view) > 1.01;
}
