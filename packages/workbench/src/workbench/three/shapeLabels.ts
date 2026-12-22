/* The names of the shapes, and the tiles the person picks them with. */

import type { useI18n } from "../../i18n/index.ts";
import { canTurn, isPaper, proportion, type ShapeId } from "./renderFormats.ts";

type T = ReturnType<typeof useI18n>["t"];

/** A tile of the chooser: a shape, and for 16:9 which way round it lies. */
export interface Tile {
  value: string;
  shape: ShapeId;
  turned: boolean;
}

/** "Vertical" is its own tile although it is 16:9 turned round. */
export const TILES: readonly Tile[] = [
  { value: "wide", shape: "wide", turned: false },
  { value: "tall", shape: "wide", turned: true },
  { value: "portrait", shape: "portrait", turned: false },
  { value: "square", shape: "square", turned: false },
  { value: "classic", shape: "classic", turned: false },
  { value: "photo", shape: "photo", turned: false },
  { value: "cinema", shape: "cinema", turned: false },
  { value: "screen", shape: "screen", turned: false },
  { value: "a4", shape: "a4", turned: false },
  { value: "a3", shape: "a3", turned: false },
  { value: "letter", shape: "letter", turned: false },
  { value: "custom", shape: "custom", turned: false },
];

export function tileValue(shape: ShapeId, turned: boolean): string {
  return shape === "wide" && turned ? "tall" : shape;
}

/** "Horizontal", "Vertical", "A4"…: what the shape is called, lying the way it does. */
export function shapeName(t: T, shape: ShapeId, turned: boolean): string {
  switch (shape) {
    case "wide":
      return turned ? t("Vertical") : t("Horizontal");
    case "portrait":
      return turned ? t("Landscape") : t("Portrait");
    case "square":
      return t("Square");
    case "classic":
    case "photo":
      return t("Classic");
    case "cinema":
      return t("Wide");
    case "a4":
      return "A4";
    case "a3":
      return "A3";
    case "letter":
      return t("Letter");
    case "screen":
      return t("As on screen");
    case "custom":
      return t("Custom");
  }
}

/** The second line of a tile: the proportion, or how the paper lies. */
export function shapeDetail(t: T, shape: ShapeId, turned: boolean): string {
  if (shape === "screen") return t("the view");
  if (shape === "custom") return t("your size");
  const upright = canTurn(shape) && turned;
  if (isPaper(shape)) return upright ? t("portrait") : t("landscape");
  const { width, height } = proportion({
    shape,
    turned,
    custom: { width: 1, height: 1 },
    view: null,
  });
  return `${width}:${height}`;
}
