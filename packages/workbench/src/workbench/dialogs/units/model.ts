import type { JsonValue } from "@bidcad/engine-client";
import { isAngleType, isLengthType } from "../../units/format.ts";
import { num } from "../common/json.ts";

/** What the Drawing Units dialog edits (the engine's LUNITS, LUPREC, AUNITS, AUPREC, ANGDIR, INSUNITS). */
export interface UnitsValues {
  lengthType: number;
  lengthPrecision: number;
  angleType: number;
  anglePrecision: number;
  /** ANGDIR: angles grow clockwise. */
  clockwise: boolean;
  /** INSUNITS: what one drawing unit means to inserted content (0 is unitless). */
  insertionUnits: number;
}

export const DEFAULT_UNIT_VALUES: UnitsValues = {
  lengthType: 2,
  lengthPrecision: 4,
  angleType: 0,
  anglePrecision: 0,
  clockwise: false,
  insertionUnits: 1,
};

/** The system variables the dialog reads (`getvar`). */
export const UNIT_VARS = ["LUNITS", "LUPREC", "AUNITS", "AUPREC", "ANGDIR", "INSUNITS"] as const;

/** The dialog values from those variables; anything missing or odd falls back to the defaults. */
export function unitsFromVars(vars: Readonly<Record<string, JsonValue | undefined>>): UnitsValues {
  const d = DEFAULT_UNIT_VALUES;
  const lengthType = num(vars.LUNITS, d.lengthType);
  const angleType = num(vars.AUNITS, d.angleType);
  return {
    lengthType: isLengthType(lengthType) ? lengthType : d.lengthType,
    lengthPrecision: clampPrecision(num(vars.LUPREC, d.lengthPrecision)),
    angleType: isAngleType(angleType) ? angleType : d.angleType,
    anglePrecision: clampPrecision(num(vars.AUPREC, d.anglePrecision)),
    clockwise: num(vars.ANGDIR, 0) === 1,
    insertionUnits: Math.min(24, Math.max(0, Math.trunc(num(vars.INSUNITS, d.insertionUnits)))),
  };
}

function clampPrecision(value: number): number {
  return Math.min(8, Math.max(0, Math.trunc(value)));
}

/** The JSON form of the `units` command for these values. */
export function unitsParams(values: UnitsValues): JsonValue {
  return {
    lunits: values.lengthType,
    luprec: values.lengthPrecision,
    aunits: values.angleType,
    auprec: values.anglePrecision,
    insunits: values.insertionUnits,
  };
}

/** The `setvar` call for the angle direction, when it changed (the `units` command has no direction yet). */
export function angleDirectionParams(initial: UnitsValues, values: UnitsValues): JsonValue | null {
  return initial.clockwise === values.clockwise ? null : { name: "ANGDIR", value: values.clockwise ? 1 : 0 };
}

export function unitsChanged(initial: UnitsValues, values: UnitsValues): boolean {
  return (
    initial.lengthType !== values.lengthType ||
    initial.lengthPrecision !== values.lengthPrecision ||
    initial.angleType !== values.angleType ||
    initial.anglePrecision !== values.anglePrecision ||
    initial.clockwise !== values.clockwise ||
    initial.insertionUnits !== values.insertionUnits
  );
}
