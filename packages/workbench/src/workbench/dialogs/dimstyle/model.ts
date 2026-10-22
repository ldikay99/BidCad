import type { ColorInfo, JsonValue } from "@bidcad/engine-client";
import { asObject, type JsonObject, num, str } from "../common/json.ts";
import { colorParam } from "../pickers/colors.ts";

/** A dimension style's fields by the engine's names (the `style` object of `dimstyle.list`). */
export type DimFields = Readonly<Record<string, JsonValue | undefined>>;

/**
 * The fields the editor exposes: every one has a form control, every one is a field the `dimstyle`
 * command accepts. A new style is sent with all of them; an existing one with those that changed.
 */
export const EDITABLE_FIELDS = [
  // Lines
  "dimLineColor",
  "dimLineweight",
  "dimLineExtend",
  "baselineSpacing",
  "suppressDim1",
  "suppressDim2",
  "extLineColor",
  "extLineweight",
  "extExtend",
  "extOffset",
  "suppressExt1",
  "suppressExt2",
  "fixedExt",
  "fixedExtLength",
  // Symbols and arrows
  "arrowBlock1",
  "arrowBlock2",
  "leaderArrowBlock",
  "arrowSize",
  "centerMark",
  "arcSymbol",
  "jogAngle",
  // Text
  "textStyle",
  "textColor",
  "textHeight",
  "textAbove",
  "textVerticalPos",
  "textJust",
  "textGap",
  "textInsideHorizontal",
  "textOutsideHorizontal",
  // Fit
  "fit",
  "textInside",
  "suppressOutsideArrows",
  "forceLineInside",
  "textMove",
  "scale",
  // Primary units
  "linearUnit",
  "decimals",
  "decimalSeparator",
  "round",
  "post",
  "linearFactor",
  "zeroSuppression",
  "angularUnit",
  "angularDecimals",
  // Alternate units
  "alt",
  "altUnit",
  "altDecimals",
  "altFactor",
  "altRound",
  "altPost",
  // Tolerances
  "tolerance",
  "limits",
  "tolPlus",
  "tolMinus",
  "tolDecimals",
  "tolScale",
  "tolJust",
] as const;

export type EditableField = (typeof EDITABLE_FIELDS)[number];

/** The style object of a `dimstyle.list` answer for a named style. */
export function fieldsFromEngine(answer: JsonValue): DimFields {
  return asObject(asObject(answer).style);
}

/** The names and the current style of a `dimstyle.list` answer without a name. */
export function styleNamesFromEngine(answer: JsonValue): { current: string; names: string[] } {
  const o = asObject(answer);
  const names = Array.isArray(o.styles) ? o.styles.filter((n): n is string => typeof n === "string") : [];
  return { current: str(o.current, "Standard"), names };
}

function isColor(value: JsonValue | undefined): value is { kind: ColorInfo["kind"]; value?: JsonValue } {
  return (
    typeof value === "object" && value !== null && !Array.isArray(value) && typeof value.kind === "string"
  );
}

/** A field value as a command parameter (colours become an index, `#rrggbb` or a name). */
export function fieldParam(value: JsonValue | undefined): JsonValue {
  if (value === undefined) return null;
  if (isColor(value)) {
    if (value.kind === "index" && typeof value.value === "number")
      return colorParam({ kind: "index", value: value.value });
    if (value.kind === "rgb" && typeof value.value === "string")
      return colorParam({ kind: "rgb", value: value.value });
    return colorParam({ kind: value.kind === "byLayer" ? "byLayer" : "byBlock" });
  }
  return value;
}

function same(a: JsonValue | undefined, b: JsonValue | undefined): boolean {
  return JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
}

/** The editable fields whose value differs between the engine's style and the edited one. */
export function changedFields(original: DimFields, edited: DimFields): JsonObject {
  const out: JsonObject = {};
  for (const field of EDITABLE_FIELDS) {
    if (!same(original[field], edited[field]) && edited[field] !== undefined)
      out[field] = fieldParam(edited[field]);
  }
  return out;
}

/** Every editable field of the edited style (for a style made from scratch). */
export function allFields(edited: DimFields): JsonObject {
  const out: JsonObject = {};
  for (const field of EDITABLE_FIELDS)
    if (edited[field] !== undefined) out[field] = fieldParam(edited[field]);
  return out;
}

/** The `dimstyle` command's parameters for saving a style. */
export function saveParams(name: string, fields: JsonObject): JsonObject {
  return { name, current: false, ...fields };
}

/** How tolerances show: the two flags of the style as one choice. */
export type ToleranceMethod = "none" | "symmetrical" | "deviation" | "limits";

export function toleranceMethod(fields: DimFields): ToleranceMethod {
  if (fields.limits === true) return "limits";
  if (fields.tolerance !== true) return "none";
  return num(fields.tolPlus, 0) === num(fields.tolMinus, 0) ? "symmetrical" : "deviation";
}

/** The fields a tolerance method sets (symmetrical keeps one value for both sides). */
export function toleranceFields(method: ToleranceMethod, fields: DimFields): Record<string, JsonValue> {
  switch (method) {
    case "none":
      return { tolerance: false, limits: false };
    case "limits":
      return { tolerance: false, limits: true };
    case "symmetrical": {
      const plus = num(fields.tolPlus, 0);
      return { tolerance: true, limits: false, tolPlus: plus, tolMinus: plus };
    }
    case "deviation":
      return { tolerance: true, limits: false };
  }
}

/** The arrowhead names the engine draws (DIMBLK values), in the order a list shows them. */
export const ARROWHEADS: readonly { value: string; id: string }[] = [
  { value: "_CLOSEDFILLED", id: "closedFilled" },
  { value: "_CLOSEDBLANK", id: "closedBlank" },
  { value: "_CLOSED", id: "closed" },
  { value: "_DOT", id: "dot" },
  { value: "_DOTSMALL", id: "dotSmall" },
  { value: "_DOTBLANK", id: "dotBlank" },
  { value: "_ORIGIN", id: "origin" },
  { value: "_ORIGIN2", id: "origin2" },
  { value: "_OPEN", id: "open" },
  { value: "_OPEN90", id: "open90" },
  { value: "_OPEN30", id: "open30" },
  { value: "_OBLIQUE", id: "oblique" },
  { value: "_ARCHTICK", id: "archTick" },
  { value: "_SMALL", id: "small" },
  { value: "_BOXFILLED", id: "boxFilled" },
  { value: "_BOXBLANK", id: "boxBlank" },
  { value: "_DATUMFILLED", id: "datumFilled" },
  { value: "_DATUMBLANK", id: "datumBlank" },
  { value: "_INTEGRAL", id: "integral" },
  { value: "_NONE", id: "none" },
];

/** The arrowhead a style shows for one end: the end's own block, else the style's general one. */
export function arrowheadOf(fields: DimFields, end: "arrowBlock1" | "arrowBlock2"): string {
  const own = str(fields[end]);
  const general = str(fields.arrowBlock);
  const raw = (own !== "" ? own : general).trim();
  if (raw === "") return "_CLOSEDFILLED";
  const normal = raw.startsWith("_") ? raw.toUpperCase() : `_${raw.toUpperCase().replaceAll(" ", "")}`;
  return ARROWHEADS.some((a) => a.value === normal) ? normal : "_CLOSEDFILLED";
}
