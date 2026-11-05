import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, type JsonObject, str } from "../common/json.ts";

/** What the engine's `cal` answers: a number or a point, and how the command line would print it. */
export interface CalcValue {
  /** The value as the command line shows it (`12.5`, `3,4`). */
  text: string;
  number: number | null;
  point: readonly [number, number] | null;
}

export function valueFromEngine(answer: JsonValue): CalcValue {
  const o = asObject(answer);
  const point = asArray(o.point);
  const x = point[0];
  const y = point[1];
  return {
    text: str(o.message),
    number: typeof o.value === "number" ? o.value : null,
    point: typeof x === "number" && typeof y === "number" ? [x, y] : null,
  };
}

/** The value as it goes into an expression: a number as is, a point as `[x,y]` (what `cal` reads back). */
export function expressionText(value: CalcValue): string {
  return value.point === null ? value.text : `[${value.text}]`;
}

/** The variables an expression can use: `ans`, the last result. */
export function variables(last: CalcValue | null): JsonObject {
  if (last === null) return {};
  if (last.point !== null) return { ans: [last.point[0], last.point[1]] };
  return last.number === null ? {} : { ans: last.number };
}

/** One line of the history. */
export interface HistoryEntry {
  id: number;
  expr: string;
  text: string;
}

export const HISTORY_LIMIT = 50;

export function pushHistory(
  history: readonly HistoryEntry[],
  entry: Omit<HistoryEntry, "id">,
): HistoryEntry[] {
  const id = (history[0]?.id ?? 0) + 1;
  return [{ id, ...entry }, ...history].slice(0, HISTORY_LIMIT);
}

/** The keypad, row by row: a key inserts its text (`kind: "text"`) or runs an action. */
export type Key =
  | { kind: "text"; label: string; insert: string }
  | { kind: "back" }
  | { kind: "clear" }
  | { kind: "equals" };

const text = (label: string, insert = label): Key => ({ kind: "text", label, insert });

export const KEYPAD: readonly (readonly Key[])[] = [
  [text("("), text(")"), text("^"), { kind: "back" }, { kind: "clear" }],
  [text("7"), text("8"), text("9"), text("/"), text("pi")],
  [text("4"), text("5"), text("6"), text("*"), text("ans")],
  [text("1"), text("2"), text("3"), text("-"), text(",")],
  [text("0"), text("."), text("["), text("+"), { kind: "equals" }],
];

/** The functions `cal` knows, grouped; a button inserts `name(`. Names are the engine's, never translated. */
export const FUNCTIONS: readonly { group: "math" | "geometry"; names: readonly string[] }[] = [
  {
    group: "math",
    names: [
      "sin",
      "cos",
      "tan",
      "asin",
      "acos",
      "atan",
      "sqrt",
      "sqr",
      "ln",
      "log",
      "exp",
      "abs",
      "round",
      "min",
      "max",
      "pow",
    ],
  },
  { group: "geometry", names: ["dist", "ang", "vec", "vec1", "ill", "plt", "pld", "rot"] },
];

export type UnitKind = "length" | "area" | "volume" | "angle";
export const UNIT_KINDS: readonly UnitKind[] = ["length", "area", "volume", "angle"];

export interface UnitInfo {
  id: string;
  symbol: string;
}

export function unitsFromEngine(answer: JsonValue): Record<UnitKind, UnitInfo[]> {
  const units = asObject(asObject(answer).units);
  const read = (kind: UnitKind): UnitInfo[] =>
    asArray(units[kind]).flatMap((item) => {
      const o = asObject(item);
      return str(o.id) === "" ? [] : [{ id: str(o.id), symbol: str(o.symbol, str(o.id)) }];
    });
  return { length: read("length"), area: read("area"), volume: read("volume"), angle: read("angle") };
}

/** The picks QuickCalc reads from the drawing. */
export type PickKind = "point" | "distance" | "angle" | "intersection";
export const PICK_POINTS: Readonly<Record<PickKind, number>> = {
  point: 1,
  distance: 2,
  angle: 2,
  intersection: 4,
};
