import type { I18n } from "@bidcad/i18n";
import type { HandlePart } from "@bidcad/protocol";
import { formatLength } from "../units/format.ts";

/** How a drawing's units are written after a number; nothing where people know no short name. */
const UNITS: readonly (readonly [number, string])[] = [
  [0.001, "mm"],
  [0.01, "cm"],
  [1, "m"],
  [1000, "km"],
  [0.0254, "in"],
  [0.3048, "ft"],
];

export function unitName(metresPerUnit: number): string {
  return UNITS.find(([size]) => Math.abs(size / metresPerUnit - 1) < 1e-6)?.[1] ?? "";
}

/** Lengths and angles as the handle comes to them, in the drawing's way of writing. */
export function handleValue(
  part: HandlePart,
  by: readonly number[],
  { metresPerUnit, lengthType, precision, locale }: HandleUnits,
): string {
  if (isTurn(part))
    return `${new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(by[0] ?? 0)}°`;
  const inFeet = lengthType === 3 || lengthType === 4;
  const one = (v: number) =>
    inFeet
      ? formatLength(v, lengthType, precision)
      : new Intl.NumberFormat(locale, { maximumFractionDigits: 4, useGrouping: false }).format(v);
  const unit = inFeet ? "" : unitName(metresPerUnit);
  return `${by.map(one).join(" ; ")}${unit === "" ? "" : ` ${unit}`}`;
}

/** A difference, with its sign. */
export function handleMore(by: number, units: HandleUnits): string {
  const text = handleValue("moveX", [Math.abs(by)], { ...units, metresPerUnit: 0 });
  return `${by < 0 ? "−" : "+"}${text}`;
}

export interface HandleUnits {
  metresPerUnit: number;
  lengthType: number;
  precision: number;
  locale: string;
}

export function isTurn(part: HandlePart): boolean {
  return part.startsWith("turn");
}

const AXIS = /[XYZ]$/;

/** What pulling a part does. */
export function handleName(t: I18n["t"], part: HandlePart): string {
  if (part === "free") return t("Move on the floor");
  if (part === "turnZ") return t("Turn");
  if (part === "moveZ") return t("Up and down");
  if (part === "sizeZ") return t("Height");
  if (part === "sizeY") return t("Depth");
  if (part === "sizeX") return t("Width");
  const axis = AXIS.exec(part)?.[0] ?? "";
  if (part.startsWith("turn")) return t("Turn about {axis}", { axis });
  if (part.startsWith("plane")) {
    const plane = { X: "YZ", Y: "XZ", Z: "XY" }[axis as "X" | "Y" | "Z"];
    return t("Move in the plane {plane}", { plane });
  }
  return t("Move along {axis}", { axis });
}
