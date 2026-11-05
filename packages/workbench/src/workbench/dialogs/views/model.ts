import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, num, pair, str } from "../common/json.ts";

/** One named view as the engine's `view` command lists it. */
export interface ViewRow {
  name: string;
  /** `Model`, `Paper space` or the layout's name. */
  space: string;
  center: readonly [number, number];
  height: number;
  width: number;
  /** A layer snapshot comes back with the view. */
  layerSnapshot: boolean;
}

export function viewsFromEngine(answer: JsonValue): ViewRow[] {
  return asArray(asObject(answer).views).flatMap((item) => {
    const o = asObject(item);
    const name = str(o.name);
    if (name === "") return [];
    return [
      {
        name,
        space: str(o.space, "Model"),
        center: pair(o.center, [0, 0]),
        height: num(o.height, 0),
        width: num(o.width, 0),
        layerSnapshot: bool(o.layerSnapshot),
      },
    ];
  });
}

/** A view name the engine accepts: 1 to 255 characters, not starting with `*`, none of `<>/\":;?*|,=\``. */
export function validViewName(name: string): boolean {
  const n = name.trim();
  return n !== "" && n.length <= 255 && !n.startsWith("*") && !/[<>/\\":;?*|,=`]/.test(n);
}

export function hasView(rows: readonly ViewRow[], name: string): boolean {
  const n = name.trim().toLowerCase();
  return rows.some((row) => row.name.toLowerCase() === n);
}

/** Two corners as the `p1` and `p2` of a window view. */
export function windowParams(
  name: string,
  snapshot: boolean,
  a: readonly [number, number],
  b: readonly [number, number],
) {
  return { option: "window", name: name.trim(), p1: [a[0], a[1]], p2: [b[0], b[1]], layerSnapshot: snapshot };
}

export interface ConfigRow {
  name: string;
  viewports: number;
}

/** The saved viewport configurations in a `-vports` list answer. */
export function configsFromEngine(answer: JsonValue): ConfigRow[] {
  return asArray(asObject(answer).configurations).flatMap((item) => {
    const o = asObject(item);
    const name = str(o.name);
    return name === "" ? [] : [{ name, viewports: num(o.viewports, 0) }];
  });
}

/** The standard arrangements: what the engine's `-vports` takes (`option` is the count, or `single`). */
export interface Arrangement {
  id: string;
  option: "single" | "2" | "3" | "4";
  /** `-vports`'s `arrangement` ("" for the engine's default). */
  arrangement: string;
}

export const ARRANGEMENTS: readonly Arrangement[] = [
  { id: "single", option: "single", arrangement: "" },
  { id: "two-vertical", option: "2", arrangement: "vertical" },
  { id: "two-horizontal", option: "2", arrangement: "horizontal" },
  { id: "three-right", option: "3", arrangement: "right" },
  { id: "three-left", option: "3", arrangement: "left" },
  { id: "three-above", option: "3", arrangement: "above" },
  { id: "three-below", option: "3", arrangement: "below" },
  { id: "three-vertical", option: "3", arrangement: "vertical" },
  { id: "three-horizontal", option: "3", arrangement: "horizontal" },
  { id: "four", option: "4", arrangement: "" },
];

/** The tiles of one arrangement as rectangles in a 0..1 box (for the little diagram), `x0, y0, x1, y1`, y up. */
export function arrangementRects(id: string): readonly (readonly [number, number, number, number])[] {
  switch (id) {
    case "two-vertical":
      return [
        [0, 0, 0.5, 1],
        [0.5, 0, 1, 1],
      ];
    case "two-horizontal":
      return [
        [0, 0.5, 1, 1],
        [0, 0, 1, 0.5],
      ];
    case "three-right":
      return [
        [0, 0.5, 0.5, 1],
        [0, 0, 0.5, 0.5],
        [0.5, 0, 1, 1],
      ];
    case "three-left":
      return [
        [0.5, 0.5, 1, 1],
        [0.5, 0, 1, 0.5],
        [0, 0, 0.5, 1],
      ];
    case "three-above":
      return [
        [0, 0.5, 1, 1],
        [0, 0, 0.5, 0.5],
        [0.5, 0, 1, 0.5],
      ];
    case "three-below":
      return [
        [0, 0, 1, 0.5],
        [0, 0.5, 0.5, 1],
        [0.5, 0.5, 1, 1],
      ];
    case "three-vertical":
      return [
        [0, 0, 1 / 3, 1],
        [1 / 3, 0, 2 / 3, 1],
        [2 / 3, 0, 1, 1],
      ];
    case "three-horizontal":
      return [
        [0, 2 / 3, 1, 1],
        [0, 1 / 3, 1, 2 / 3],
        [0, 0, 1, 1 / 3],
      ];
    case "four":
      return [
        [0, 0.5, 0.5, 1],
        [0.5, 0.5, 1, 1],
        [0, 0, 0.5, 0.5],
        [0.5, 0, 1, 0.5],
      ];
    default:
      return [[0, 0, 1, 1]];
  }
}
