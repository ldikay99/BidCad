import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, type JsonObject, num, str } from "../common/json.ts";

/** The constraint types AUTOCONSTRAIN may apply, as the engine names them (`autoTypes`). */
export const AUTO_TYPES = [
  "Coincident",
  "Collinear",
  "Concentric",
  "Equal",
  "Fix",
  "Horizontal",
  "Parallel",
  "Perpendicular",
  "Smooth",
  "Symmetric",
  "Tangent",
  "Vertical",
] as const;

export type AutoType = (typeof AUTO_TYPES)[number];

/** The engine's constraint settings (`constraintsettings`). */
export interface ConstraintSettings {
  infer: boolean;
  distanceTolerance: number;
  angleTolerance: number;
  autoTypes: AutoType[];
  barsVisible: boolean;
  dimsVisible: boolean;
  barTransparency: number;
}

export const TOLERANCE_LIMITS = {
  distance: { min: 0, max: 1e6 },
  angle: { min: 0, max: 45 },
  transparency: { min: 0, max: 90 },
} as const;

export function settingsFromEngine(answer: JsonValue): ConstraintSettings {
  const o = asObject(answer);
  const known = new Set<string>(AUTO_TYPES);
  return {
    infer: bool(o.infer),
    distanceTolerance: num(o.distanceTolerance, 0.05),
    angleTolerance: num(o.angleTolerance, 1),
    autoTypes: asArray(o.autoTypes).filter((x): x is AutoType => typeof x === "string" && known.has(x)),
    barsVisible: bool(o.barsVisible, true),
    dimsVisible: bool(o.dimsVisible, true),
    barTransparency: num(o.barTransparency, 50),
  };
}

/** The `constraintsettings` call for what changed (`null` when nothing did). */
export function settingsParams(before: ConstraintSettings, after: ConstraintSettings): JsonObject | null {
  const params: JsonObject = {};
  if (before.infer !== after.infer) params.infer = after.infer;
  if (before.distanceTolerance !== after.distanceTolerance)
    params.distanceTolerance = after.distanceTolerance;
  if (before.angleTolerance !== after.angleTolerance) params.angleTolerance = after.angleTolerance;
  if (before.barsVisible !== after.barsVisible) params.barsVisible = after.barsVisible;
  if (before.dimsVisible !== after.dimsVisible) params.dimsVisible = after.dimsVisible;
  if (before.barTransparency !== after.barTransparency) params.barTransparency = after.barTransparency;
  const was = [...before.autoTypes].sort().join(",");
  const now = [...after.autoTypes].sort().join(",");
  if (was !== now) params.autoTypes = [...after.autoTypes];
  return Object.keys(params).length === 0 ? null : params;
}

/** One constraint of the drawing (`constraints.inspect`). */
export interface ConstraintRow {
  id: number;
  /** The engine's kind: `coincident`, `radius`, `distance:aligned`, ... */
  kind: string;
  /** Handles (upper-case hex) of the objects it ties together. */
  handles: string[];
  /** Dimensional constraints: the parameter name and its expression. */
  name: string;
  expr: string;
}

export interface ConstraintsReport {
  constraints: ConstraintRow[];
  /** The engine's one-line account of the degrees of freedom ("" when it has none). */
  freedom: string;
  satisfied: boolean;
}

function kindOf(value: JsonValue | undefined): string {
  if (typeof value === "string") return value;
  const o = asObject(value);
  const [key, axis] = Object.entries(o)[0] ?? ["", ""];
  return key === "" ? "" : `${key}:${str(axis)}`;
}

export function reportFromEngine(answer: JsonValue): ConstraintsReport {
  const o = asObject(answer);
  const constraints = asArray(o.constraints).map((item) => {
    const c = asObject(item);
    const handles = asArray(c.refs).flatMap((ref) => {
      const handle = asObject(ref).handle;
      if (typeof handle === "number" && Number.isFinite(handle)) return [handle.toString(16).toUpperCase()];
      return typeof handle === "string" && handle !== "" ? [handle.toUpperCase()] : [];
    });
    return {
      id: num(c.id, 0),
      kind: kindOf(c.kind),
      handles: [...new Set(handles)],
      name: str(c.name),
      expr: str(c.expr),
    };
  });
  return {
    constraints,
    freedom: str(asObject(o.dof).message),
    satisfied: bool(o.satisfied, true),
  };
}

/** The constraints that tie at least one of the `selection` handles (all of them when it is empty). */
export function constraintsOf(
  rows: readonly ConstraintRow[],
  selection: readonly string[] | null,
): ConstraintRow[] {
  if (selection === null) return [...rows];
  const wanted = new Set(selection.map((h) => h.toUpperCase()));
  return rows.filter((row) => row.handles.some((h) => wanted.has(h)));
}

export function isDimensional(kind: string): boolean {
  return kind.startsWith("distance:") || kind === "angular" || kind === "radius" || kind === "diameter";
}

/** The `delconstraint` call that removes these constraints. */
export function deleteParams(ids: readonly number[]): JsonObject {
  return { ids: [...ids] };
}
