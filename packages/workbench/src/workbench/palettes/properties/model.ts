import type { JsonValue } from "@bidcad/engine-client";

/*
 * What the properties palette reads from the engine's `properties` command (a JSON object per object)
 * and how it decides what to show: the one value the whole selection shares, or "varies". The engine
 * words the values; nothing here changes them.
 */

type Json = { readonly [key: string]: JsonValue | undefined };

function record(value: unknown): Json {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Json) : {};
}

function finite(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

/** One selected object as `properties` describes it. */
export interface PropObject {
  handle: string;
  /** "Line", "Circle", "Arc", "Text", "MText", "Polyline", … */
  type: string;
  layer: string;
  /** The engine's name of the colour ("ByLayer", "Red", "color 30"). */
  color: string;
  linetype: string;
  /** "ByLayer", "0.25 mm". */
  lineweight: string;
  ltscale: number | undefined;
  /** "ByLayer", "ByBlock" or a percentage, as text. */
  transparency: string;
  /** Per-kind fields as the engine stores them (`center`, `radius`, `a`, `b`, …). */
  geometry: Json;
  /** Derived numbers: `length`, `angle`, `area`, `diameter`, `circumference`, `arcLength`, `totalAngle`. */
  derived: Readonly<Record<string, number>>;
  /** Corners of the bounding box, when the engine gave them. */
  bounds: readonly [readonly [number, number], readonly [number, number]] | undefined;
}

const DERIVED = ["length", "angle", "area", "diameter", "circumference", "arcLength", "totalAngle"] as const;

/** Reads the `properties` command's answer; anything unexpected is skipped, never thrown. */
export function parseObjects(value: JsonValue | undefined): PropObject[] {
  const objects = record(value).objects;
  if (!Array.isArray(objects)) return [];
  const out: PropObject[] = [];
  for (const raw of objects) {
    const o = record(raw);
    if (typeof o.handle !== "string" || typeof o.type !== "string") continue;
    const derived: Record<string, number> = {};
    for (const key of DERIVED) {
      const n = finite(o[key]);
      if (n !== undefined) derived[key] = n;
    }
    const b = o.bounds;
    const corner = (c: unknown): [number, number] | undefined => {
      if (!Array.isArray(c)) return undefined;
      const [x, y] = c;
      return finite(x) !== undefined && finite(y) !== undefined ? [x as number, y as number] : undefined;
    };
    const lo = Array.isArray(b) ? corner(b[0]) : undefined;
    const hi = Array.isArray(b) ? corner(b[1]) : undefined;
    out.push({
      handle: o.handle,
      type: o.type,
      layer: typeof o.layer === "string" ? o.layer : "",
      color: typeof o.color === "string" ? o.color : "",
      linetype: typeof o.linetype === "string" ? o.linetype : "",
      lineweight: typeof o.lineweight === "string" ? o.lineweight : "",
      ltscale: finite(o.ltscale),
      transparency: String(o.transparency ?? ""),
      geometry: record(o.geometry),
      derived,
      bounds: lo !== undefined && hi !== undefined ? [lo, hi] : undefined,
    });
  }
  return out;
}

/** The value a group of objects shares. */
export type Shared<T> = { kind: "none" } | { kind: "same"; value: T } | { kind: "varies" };

/** `same` when every value is equal (by `Object.is`), `varies` when two differ, `none` for no values. */
export function shared<T>(values: readonly T[]): Shared<T> {
  const [first, ...rest] = values;
  if (values.length === 0 || first === undefined) return { kind: "none" };
  return rest.every((v) => Object.is(v, first)) ? { kind: "same", value: first } : { kind: "varies" };
}

/** A value the engine reported as one for the whole selection (`null` is the engine's word for "differs"). */
export function fromCommon<T>(value: T | null | undefined, count: number): Shared<T> {
  if (count === 0) return { kind: "none" };
  return value === null || value === undefined ? { kind: "varies" } : { kind: "same", value };
}

/** Radians to degrees, for the angles the engine stores in radians. */
export function degrees(radians: number): number {
  return (radians * 180) / Math.PI;
}

/** The ids of the kinds the palette knows how to show and edit beyond the general properties. */
export type FieldKind = "number" | "angle" | "point" | "text" | "bool";

/** One per-kind row: where its value comes from and which `properties.set` parameter changes it. */
export interface GeometryField {
  /** Stable key; also the label's catalog key (see `GeometryLabel`). */
  key: GeometryLabel;
  kind: FieldKind;
  /** The value, or `undefined` when this object does not have it. */
  read: (o: PropObject) => number | string | boolean | undefined;
  /** The `properties.set` parameter that changes it; absent: read only. */
  param?: string;
}

export type GeometryLabel =
  | "Start"
  | "End"
  | "Center"
  | "Radius"
  | "Diameter"
  | "Circumference"
  | "Area"
  | "Length"
  | "Angle"
  | "Start angle"
  | "End angle"
  | "Arc length"
  | "Total angle"
  | "Text"
  | "Height"
  | "Width"
  | "Rotation"
  | "Position"
  | "Closed";

/** A coordinate as the engine reads one (a plain number, a point, never a decimal comma). */
export function coordinate(value: number): string {
  return String(Math.abs(value) < 5e-7 ? 0 : Math.round(value * 1e6) / 1e6);
}

function point(value: unknown): string | undefined {
  const p = record(value);
  const x = finite(p.x);
  const y = finite(p.y);
  return x === undefined || y === undefined ? undefined : `${coordinate(x)}, ${coordinate(y)}`;
}

const geo = (key: string) => (o: PropObject) => o.geometry[key];
const num = (key: string) => (o: PropObject) => finite(o.geometry[key]);
const derived = (key: (typeof DERIVED)[number]) => (o: PropObject) => o.derived[key];
const deg = (key: string) => (o: PropObject) => {
  const n = finite(o.geometry[key]);
  return n === undefined ? undefined : degrees(n);
};

/** The fields shown for one object kind (the engine's `properties` type name). */
export function geometryFields(type: string): GeometryField[] {
  switch (type) {
    case "Line":
      return [
        { key: "Start", kind: "point", read: (o) => point(o.geometry.a), param: "start" },
        { key: "End", kind: "point", read: (o) => point(o.geometry.b), param: "end" },
        { key: "Length", kind: "number", read: derived("length"), param: "length" },
        { key: "Angle", kind: "angle", read: derived("angle"), param: "angle" },
      ];
    case "Circle":
      return [
        { key: "Center", kind: "point", read: (o) => point(o.geometry.center), param: "center" },
        { key: "Radius", kind: "number", read: num("radius"), param: "radius" },
        { key: "Diameter", kind: "number", read: derived("diameter"), param: "diameter" },
        { key: "Circumference", kind: "number", read: derived("circumference"), param: "circumference" },
        { key: "Area", kind: "number", read: derived("area"), param: "area" },
      ];
    case "Arc":
      return [
        { key: "Center", kind: "point", read: (o) => point(o.geometry.center), param: "center" },
        { key: "Radius", kind: "number", read: num("radius"), param: "radius" },
        { key: "Start angle", kind: "angle", read: deg("start"), param: "startAngle" },
        { key: "End angle", kind: "angle", read: deg("end"), param: "endAngle" },
        { key: "Arc length", kind: "number", read: derived("arcLength") },
        { key: "Total angle", kind: "angle", read: derived("totalAngle") },
      ];
    case "Text":
      return [
        { key: "Text", kind: "text", read: (o) => stringOf(geo("value")(o)), param: "text" },
        { key: "Height", kind: "number", read: num("height"), param: "height" },
        { key: "Rotation", kind: "angle", read: deg("rotation"), param: "rotation" },
        { key: "Position", kind: "point", read: (o) => point(o.geometry.insert) },
      ];
    case "MText":
      return [
        { key: "Height", kind: "number", read: num("height"), param: "height" },
        { key: "Rotation", kind: "angle", read: deg("rotation"), param: "rotation" },
      ];
    case "Polyline":
      return [
        { key: "Length", kind: "number", read: derived("length") },
        { key: "Area", kind: "number", read: derived("area") },
        { key: "Closed", kind: "bool", read: (o) => boolOf(geo("closed")(o)), param: "closed" },
      ];
    default:
      return [];
  }
}

function stringOf(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

function boolOf(value: unknown): boolean | undefined {
  return typeof value === "boolean" ? value : undefined;
}

/** Formats a number for display: no grouping, at most six decimals, the language's decimal separator. */
export function formatNumber(value: number, locale: string): string {
  const n = Math.abs(value) < 5e-7 ? 0 : value;
  return new Intl.NumberFormat(locale, { useGrouping: false, maximumFractionDigits: 6 }).format(n);
}

/**
 * Reads a number the person typed (`12.5` or `12,5`). `undefined` when it is not a plain finite number;
 * the engine still validates what the number means.
 */
export function parseNumber(text: string): number | undefined {
  const normal = text.trim().replace(",", ".");
  if (normal === "" || !/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?$/i.test(normal)) return undefined;
  const n = Number(normal);
  return Number.isFinite(n) ? n : undefined;
}

/** Counts per object kind in the order the engine lists them. */
export interface KindLine {
  kind: string;
  count: number;
}

/** The values to offer for the transparency list: ByLayer, ByBlock and steps of 10 up to 90. */
export const TRANSPARENCY_STEPS: readonly string[] = [
  "ByLayer",
  "ByBlock",
  "0",
  "10",
  "20",
  "30",
  "40",
  "50",
  "60",
  "70",
  "80",
  "90",
];
