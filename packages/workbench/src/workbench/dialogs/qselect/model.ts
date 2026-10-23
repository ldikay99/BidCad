import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, type JsonObject, num, str } from "../common/json.ts";

/** What the drawing (or the selection) holds, as `qselect.info` reports it. */
export interface QuickSelectInfo {
  count: number;
  types: { type: string; count: number }[];
  /** The properties the objects of the chosen type have. */
  properties: string[];
}

export function infoFromEngine(answer: JsonValue): QuickSelectInfo {
  const o = asObject(answer);
  return {
    count: num(o.count, 0),
    types: asArray(o.types)
      .map((raw) => {
        const t = asObject(raw);
        return { type: str(t.type), count: num(t.count, 0) };
      })
      .filter((t) => t.type !== ""),
    properties: asArray(o.properties).filter((p): p is string => typeof p === "string" && p !== ""),
  };
}

export type Operator = "=" | "!=" | ">" | "<" | "*";
export const OPERATORS: readonly Operator[] = ["=", "!=", ">", "<", "*"];

export type ApplyTo = "drawing" | "selection";
/** `include`: the matches make the new selection; `exclude`: everything else does. */
export type Mode = "include" | "exclude";

export interface QuickSelectSettings {
  applyTo: ApplyTo;
  /** `""`: any type. */
  type: string;
  /** `""`: no property filter (every object of the type). */
  property: string;
  operator: Operator;
  value: string;
  mode: Mode;
  /** Add the result to the current selection instead of replacing it (with `include`). */
  append: boolean;
}

export const DEFAULT_QUICK_SELECT: QuickSelectSettings = {
  applyTo: "drawing",
  type: "",
  property: "",
  operator: "=",
  value: "",
  mode: "include",
  append: false,
};

/** Whether the settings can be applied (a property filter needs a value, except a wildcard). */
export function isComplete(s: QuickSelectSettings): boolean {
  if (s.property === "") return true;
  return s.operator === "*" || s.value.trim() !== "";
}

/** The JSON form of QSELECT for the dialog's settings. */
export function quickSelectParams(s: QuickSelectSettings): JsonObject {
  const params: JsonObject = {
    applyTo: s.applyTo,
    mode: s.mode === "exclude" ? "exclude" : s.append ? "append" : "new",
  };
  if (s.type !== "") params.type = s.type;
  if (s.property !== "") {
    params.property = s.property;
    params.operator = s.operator;
    params.value = s.operator === "*" && s.value === "" ? "*" : s.value;
  }
  return params;
}

/** The parameters of `qselect.info` for the choices that decide what to list. */
export function infoParams(applyTo: ApplyTo, type: string): JsonObject {
  const params: JsonObject = { applyTo };
  if (type !== "") params.type = type;
  return params;
}
