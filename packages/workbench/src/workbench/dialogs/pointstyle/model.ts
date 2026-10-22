import type { JsonValue } from "@bidcad/engine-client";
import { num } from "../common/json.ts";

/** PDMODE: a shape 0 to 4 plus 32 (circle) and/or 64 (square). */
export interface PointStyleValues {
  mode: number;
  /** PDSIZE: positive is absolute drawing units, zero or negative is a percentage of the screen. */
  size: number;
}

/** The 20 point styles in the order the grid shows them: five shapes, with none, a circle, a square or both. */
export const POINT_MODES: readonly number[] = [
  0, 1, 2, 3, 4, 32, 33, 34, 35, 36, 64, 65, 66, 67, 68, 96, 97, 98, 99, 100,
];

export function isPointMode(mode: number): boolean {
  return POINT_MODES.includes(mode);
}

export function pointStyleFromVars(vars: Readonly<Record<string, JsonValue | undefined>>): PointStyleValues {
  const mode = Math.trunc(num(vars.PDMODE, 0));
  return { mode: isPointMode(mode) ? mode : 0, size: num(vars.PDSIZE, 0) };
}

/** Whether the size is a percentage of the screen (PDSIZE zero or negative). */
export function isRelativeSize(size: number): boolean {
  return size <= 0;
}

/** The percentage shown for a relative size (PDSIZE 0 is the default 5 %). */
export function percentOf(size: number): number {
  return size === 0 ? 5 : Math.abs(size);
}

/** PDSIZE for a relative size of `percent` per cent of the screen height. */
export function relativeSize(percent: number): number {
  return -Math.abs(percent);
}

/** The JSON form of the `ddptype` command. */
export function pointStyleParams(values: PointStyleValues): JsonValue {
  return { pdmode: values.mode, pdsize: values.size };
}

export function pointStyleChanged(a: PointStyleValues, b: PointStyleValues): boolean {
  return a.mode !== b.mode || a.size !== b.size;
}
