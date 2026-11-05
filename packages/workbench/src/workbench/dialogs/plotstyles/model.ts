import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, num, str } from "../common/json.ts";

/** One plot style table as `stylesmanager` lists it. */
export interface TableSummary {
  name: string;
  description: string;
  /** `colorDependent` (.ctb: one style per index colour) or `named` (.stb). */
  kind: "colorDependent" | "named";
  styles: number;
  /** The drawing keeps its own copy (it can be deleted); built-in tables cannot be. */
  inDrawing: boolean;
  builtin: boolean;
}

export type EndStyle = "object" | "butt" | "square" | "round" | "diamond";
export type JoinStyle = "object" | "miter" | "bevel" | "round" | "diamond";
export type FillStyle =
  | "object"
  | "solid"
  | "checkerboard"
  | "crosshatch"
  | "diamonds"
  | "horizontalBars"
  | "slantLeft"
  | "slantRight"
  | "squareDots"
  | "verticalBars";

export const END_STYLES: readonly EndStyle[] = ["object", "butt", "square", "round", "diamond"];
export const JOIN_STYLES: readonly JoinStyle[] = ["object", "miter", "bevel", "round", "diamond"];
export const FILL_STYLES: readonly FillStyle[] = [
  "object",
  "solid",
  "checkerboard",
  "crosshatch",
  "diamonds",
  "horizontalBars",
  "slantLeft",
  "slantRight",
  "squareDots",
  "verticalBars",
];

/** The lineweights a pen can have, in millimetres (the standard list). */
export const LINEWEIGHTS_MM: readonly number[] = [
  0, 0.05, 0.09, 0.13, 0.15, 0.18, 0.2, 0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.53, 0.6, 0.7, 0.8, 0.9, 1, 1.06,
  1.2, 1.4, 1.58, 2, 2.11,
];

/** One plot style (a pen) of a table. */
export interface StyleRow {
  name: string;
  description: string;
  /** `#RRGGBB`, or `null` to use the object's colour. */
  color: string | null;
  grayscale: boolean;
  /** Ink intensity, 0 to 100 percent. */
  screening: number;
  /** A linetype name, or `null` to use the object's. */
  linetype: string | null;
  /** Millimetres, or `null` to use the object's. */
  lineweight: number | null;
  end: EndStyle;
  join: JoinStyle;
  fill: FillStyle;
}

export interface TableDetail extends TableSummary {
  rows: StyleRow[];
}

/** The changes to one style (what `stylesmanager set` takes as `style`, minus the name). */
export interface StylePatch {
  color?: string | null;
  grayscale?: boolean;
  screening?: number;
  linetype?: string | null;
  /** Millimetres, or `null` for the object's. */
  lineweight?: number | null;
  end?: EndStyle;
  join?: JoinStyle;
  fill?: FillStyle;
  description?: string;
}

function pick<T extends string>(value: JsonValue | undefined, allowed: readonly T[], fallback: T): T {
  return allowed.find((a) => a === value) ?? fallback;
}

export function parseSummary(value: JsonValue | undefined): TableSummary {
  const o = asObject(value);
  return {
    name: str(o.name),
    description: str(o.description),
    kind: o.kind === "named" ? "named" : "colorDependent",
    styles: num(o.styles, 0),
    inDrawing: bool(o.inDrawing),
    builtin: bool(o.builtin),
  };
}

export function parseTables(value: JsonValue | undefined): TableSummary[] {
  return asArray(asObject(value).tables)
    .map(parseSummary)
    .filter((t) => t.name !== "");
}

function parseRow(value: JsonValue | undefined): StyleRow {
  const o = asObject(value);
  const color = typeof o.color === "string" && /^#[0-9a-f]{6}$/i.test(o.color) ? o.color.toUpperCase() : null;
  const hundredths = typeof o.lineweight === "number" && Number.isFinite(o.lineweight) ? o.lineweight : null;
  return {
    name: str(o.name),
    description: str(o.description),
    color,
    grayscale: bool(o.grayscale),
    screening: Math.min(100, Math.max(0, Math.round(num(o.screening, 100)))),
    linetype: typeof o.linetype === "string" && o.linetype !== "" ? o.linetype : null,
    lineweight: hundredths === null ? null : hundredths / 100,
    end: pick(o.end, END_STYLES, "object"),
    join: pick(o.join, JOIN_STYLES, "object"),
    fill: pick(o.fill, FILL_STYLES, "object"),
  };
}

/** A table as `stylesmanager get` and `set` answer. */
export function parseTable(value: JsonValue | undefined): TableDetail {
  const o = asObject(value);
  const rows = asArray(o.styles)
    .map(parseRow)
    .filter((r) => r.name !== "");
  return { ...parseSummary(value), styles: rows.length, rows };
}

/** The `stylesmanager` parameters that apply `patch` to style `style` of table `table`. */
export function setParams(table: string, style: string, patch: StylePatch): Record<string, JsonValue> {
  const s: Record<string, JsonValue> = { name: style };
  if (patch.color !== undefined) s.color = patch.color;
  if (patch.grayscale !== undefined) s.grayscale = patch.grayscale;
  if (patch.screening !== undefined) s.screening = patch.screening;
  if (patch.linetype !== undefined) s.linetype = patch.linetype;
  if (patch.lineweight !== undefined) s.lineweight = patch.lineweight;
  if (patch.end !== undefined) s.end = patch.end;
  if (patch.join !== undefined) s.join = patch.join;
  if (patch.fill !== undefined) s.fill = patch.fill;
  return { action: "set", name: table, style: s };
}

/** The index colour a colour-dependent table's style (`Color_12`) applies to, or `null`. */
export function indexOfStyle(row: StyleRow): number | null {
  const m = /^Color_(\d{1,3})$/.exec(row.name);
  const n = m === null ? Number.NaN : Number(m[1]);
  return Number.isInteger(n) && n >= 1 && n <= 255 ? n : null;
}

/** A table name without the extension the engine adds (`.ctb` or `.stb`). */
export function stem(name: string): string {
  return name.replace(/\.(ctb|stb)$/i, "");
}

/** A screening value typed by a person: 0 to 100, whole percent; `null` when it is not one. */
export function parseScreening(text: string): number | null {
  const t = text.trim().replace(",", ".");
  if (t === "") return null;
  const n = Number(t);
  return Number.isFinite(n) && n >= 0 && n <= 100 ? Math.round(n) : null;
}

/** A style name a person may add to a named table (not empty, at most 255 characters, new). */
export function validStyleName(name: string, existing: readonly StyleRow[]): boolean {
  const n = name.trim();
  return n !== "" && n.length <= 255 && !existing.some((r) => r.name.toLowerCase() === n.toLowerCase());
}

/** The drawing's plot style mode: which kind of table its layouts are meant to use. */
export type StyleMode = "colorDependent" | "named";

export function parseMode(value: JsonValue | undefined): StyleMode {
  return asObject(value).mode === "named" ? "named" : "colorDependent";
}

/** A layout and the plot style table its page setup uses (`None` for no table). */
export interface LayoutTable {
  layout: string;
  table: string;
}

/** `stylesmanager` `list`'s layouts. */
export function parseLayoutTables(value: JsonValue | undefined): LayoutTable[] {
  return asArray(asObject(value).layouts)
    .map((v) => {
      const o = asObject(v);
      return { layout: str(o.name), table: str(o.plotStyleTable, "None") || "None" };
    })
    .filter((l) => l.layout !== "");
}

/** The warnings an answer carries (a table of the other kind than the drawing's mode, …). */
export function parseWarnings(value: JsonValue | undefined): string[] {
  return asArray(asObject(value).warnings)
    .map((w) => str(w))
    .filter((w) => w !== "");
}

/** The pen of an index colour in a colour-dependent table (`Color_12`), if the table has one. */
export function penOfIndex(rows: readonly StyleRow[], index: number): StyleRow | undefined {
  return rows.find((r) => indexOfStyle(r) === index);
}

/** An index colour typed by a person (1 to 255), or `null`. */
export function parseIndex(text: string): number | null {
  const t = text.trim();
  if (!/^\d{1,3}$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= 255 ? n : null;
}

/** A table name a person may create (the engine adds the extension). */
export function validTableName(name: string, existing: readonly TableSummary[]): boolean {
  const n = stem(name.trim());
  // biome-ignore lint/suspicious/noControlCharactersInRegex: control characters are what it refuses.
  if (n === "" || n.length > 200 || /[\\/:*?"<>|\u0000-\u001f]/.test(n)) return false;
  return !existing.some((t) => stem(t.name).toLowerCase() === n.toLowerCase());
}
