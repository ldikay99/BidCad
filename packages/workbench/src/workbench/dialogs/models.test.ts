// The pure side of the dialogs: reading what the engine answers and building the commands that follow
// from an edit (the `options`, `units`, `ddptype` and `linetype` parameters).
import { describe, expect, it } from "vitest";
import { PROFILE } from "../../../test/dialogs.ts";
import { asArray, asObject, bool, num, pair, parseNumber, str } from "./common/json.ts";
import {
  DRAFTING_VARS,
  draftingChanged,
  draftingFromProfile,
  draftingParams,
  POLAR_INCREMENTS,
  validAngleList,
} from "./drafting/model.ts";
import { isBuiltIn, linetypeOperations, scalesFromVars, visibleLinetypes } from "./linetypes/model.ts";
import { dialogFor } from "./model.ts";
import { OPTION_VARS } from "./options/model.ts";
import { currentColorFromVars } from "./pickers/CurrentPropertyDialogs.tsx";
import {
  isPointMode,
  isRelativeSize,
  POINT_MODES,
  percentOf,
  pointStyleChanged,
  pointStyleFromVars,
  pointStyleParams,
  relativeSize,
} from "./pointstyle/model.ts";
import {
  angleDirectionParams,
  DEFAULT_UNIT_VALUES,
  unitsChanged,
  unitsFromVars,
  unitsParams,
} from "./units/model.ts";

describe("reading the engine's answers", () => {
  it("narrows JSON without throwing", () => {
    expect(asObject({ a: 1 })).toEqual({ a: 1 });
    expect(asObject([1])).toEqual({});
    expect(asObject(null)).toEqual({});
    expect(asArray([1, 2])).toEqual([1, 2]);
    expect(asArray("x")).toEqual([]);
    expect(num(3, 0)).toBe(3);
    expect(num("3", 7)).toBe(7);
    expect(num(Number.NaN, 7)).toBe(7);
    expect(str("a")).toBe("a");
    expect(str(1, "d")).toBe("d");
    expect(bool(1)).toBe(true);
    expect(bool(0)).toBe(false);
    expect(bool(undefined, true)).toBe(true);
    expect(pair([1, 2], [0, 0])).toEqual([1, 2]);
    expect(pair([1], [5, 6])).toEqual([5, 6]);
  });

  it("parses typed numbers with a dot or a comma", () => {
    expect(parseNumber("2.5")).toBe(2.5);
    expect(parseNumber(" 2,5 ")).toBe(2.5);
    expect(parseNumber("")).toBeNull();
    expect(parseNumber("abc")).toBeNull();
    expect(parseNumber("1e999")).toBeNull();
  });
});

describe("which commands open a dialog", () => {
  it("knows the dialog commands and nothing else", () => {
    expect(dialogFor("units")).toEqual({ kind: "units" });
    expect(dialogFor("layer")).toEqual({ kind: "layerManager" });
    expect(dialogFor("dimstyle")).toEqual({ kind: "dimStyle" });
    expect(dialogFor("dimstyle.dimension")).toEqual({ kind: "dimStyle" });
    expect(dialogFor("help.about")).toEqual({ kind: "about" });
    expect(dialogFor("help.commands")).toEqual({ kind: "commandReference" });
    expect(dialogFor("help.shortcuts")).toEqual({ kind: "shortcuts" });
    expect(dialogFor("line")).toBeUndefined();
    expect(dialogFor("constructor")).toBeUndefined();
    expect(dialogFor("__proto__")).toBeUndefined();
  });
});

describe("units", () => {
  it("reads the system variables and falls back to the defaults", () => {
    expect(unitsFromVars({ LUNITS: 4, LUPREC: 3, AUNITS: 1, AUPREC: 2, ANGDIR: 1, INSUNITS: 6 })).toEqual({
      lengthType: 4,
      lengthPrecision: 3,
      angleType: 1,
      anglePrecision: 2,
      clockwise: true,
      insertionUnits: 6,
    });
    expect(unitsFromVars({})).toEqual(DEFAULT_UNIT_VALUES);
    expect(unitsFromVars({ LUNITS: 99, LUPREC: 99, AUNITS: -1, INSUNITS: 999 })).toMatchObject({
      lengthType: 2,
      lengthPrecision: 8,
      angleType: 0,
      insertionUnits: 24,
    });
  });

  it("builds the units command and sends the direction only when it changed", () => {
    const initial = unitsFromVars({ LUNITS: 2, LUPREC: 4, AUNITS: 0, AUPREC: 0, ANGDIR: 0, INSUNITS: 4 });
    const edited = { ...initial, lengthPrecision: 2, clockwise: true };
    expect(unitsParams(edited)).toEqual({ lunits: 2, luprec: 2, aunits: 0, auprec: 0, insunits: 4 });
    expect(angleDirectionParams(initial, edited)).toEqual({ name: "ANGDIR", value: 1 });
    expect(angleDirectionParams(initial, { ...initial, lengthPrecision: 1 })).toBeNull();
    expect(unitsChanged(initial, initial)).toBe(false);
    expect(unitsChanged(initial, edited)).toBe(true);
  });
});

describe("drafting settings", () => {
  const initial = draftingFromProfile(PROFILE);
  const raw = { autosnap: 61, polarMode: 0 };

  it("reads the profile", () => {
    expect(initial).toMatchObject({
      snapOn: false,
      snapX: 0.5,
      gridOn: true,
      gridMajor: 5,
      polarOn: true,
      trackOn: true,
      polarAngle: 90,
      osnapOn: true,
      osnapModes: 4133,
      dynOn: true,
      dynCartesian: false,
      dynPrompt: true,
      dynGripDims: 31,
      dynDimVisibility: 1,
    });
  });

  it("sends nothing for untouched values and only what changed otherwise", () => {
    expect(draftingParams(initial, { ...initial }, raw)).toEqual({});
    expect(draftingChanged(initial, { ...initial })).toBe(false);
    const edited = { ...initial, snapOn: true, gridY: 2, polarOn: false, osnapOn: false };
    expect(draftingParams(initial, edited, raw)).toEqual({
      SNAPMODE: 1,
      GRIDUNIT: [0.5, 2],
      AUTOSNAP: 61 & ~8,
      OSMODE: 4133 | 16384,
    });
  });

  it("keeps the other bits of AUTOSNAP and POLARMODE", () => {
    const edited = { ...initial, trackOn: false, shiftAcquire: true, additionalAngles: true };
    const params = draftingParams(initial, edited, { autosnap: 61 | 2, polarMode: 16 });
    expect(params.AUTOSNAP).toBe(61 - 16 + 2);
    expect(params.POLARMODE).toBe(16 | 8 | 4);
  });

  it("only names variables the options command takes", () => {
    const names = Object.keys(PROFILE);
    expect(DRAFTING_VARS.filter((v) => !names.includes(v))).toEqual([]);
    expect(OPTION_VARS.filter((v) => !names.includes(v))).toEqual([]);
  });

  it("checks the additional angles the way the engine does", () => {
    expect(validAngleList("")).toBe(true);
    expect(validAngleList("15;37.5; 90")).toBe(true);
    expect(validAngleList("15;x")).toBe(false);
    expect(validAngleList("1;2;3;4;5;6;7;8;9;10;11")).toBe(false);
    expect(POLAR_INCREMENTS[0]).toBe(90);
  });
});

describe("point style", () => {
  it("lists the twenty styles and reads PDMODE and PDSIZE", () => {
    expect(POINT_MODES).toHaveLength(20);
    expect(POINT_MODES.every(isPointMode)).toBe(true);
    expect(isPointMode(5)).toBe(false);
    expect(pointStyleFromVars({ PDMODE: 99, PDSIZE: -7 })).toEqual({ mode: 99, size: -7 });
    expect(pointStyleFromVars({ PDMODE: 5 })).toEqual({ mode: 0, size: 0 });
  });

  it("tells relative sizes (percent of the screen) from absolute ones", () => {
    expect(isRelativeSize(0)).toBe(true);
    expect(isRelativeSize(-3)).toBe(true);
    expect(isRelativeSize(2)).toBe(false);
    expect(percentOf(0)).toBe(5);
    expect(percentOf(-3)).toBe(3);
    expect(relativeSize(4)).toBe(-4);
    expect(pointStyleParams({ mode: 34, size: -5 })).toEqual({ pdmode: 34, pdsize: -5 });
    expect(pointStyleChanged({ mode: 0, size: 0 }, { mode: 0, size: 0 })).toBe(false);
  });
});

describe("linetype manager", () => {
  const initial = { current: "ByLayer", globalScale: 1, objectScale: 1, deleted: [] };

  it("builds purge, current and the two scales, only for what changed", () => {
    expect(linetypeOperations(initial, initial)).toEqual([]);
    expect(
      linetypeOperations(initial, {
        current: "Dashed",
        globalScale: 2,
        objectScale: 0.5,
        deleted: ["HIDDEN", "DOT"],
      }),
    ).toEqual([
      { id: "purge", params: { type: "linetypes", names: "HIDDEN,DOT" } },
      { id: "linetype", params: { current: "Dashed" } },
      { id: "ltscale", params: { scale: 2 } },
      { id: "setvar", params: { name: "CELTSCALE", value: 0.5 } },
    ]);
  });

  it("protects the built-in linetypes and hides the deleted ones", () => {
    expect(["ByLayer", "bylayer", "ByBlock", "Continuous"].every(isBuiltIn)).toBe(true);
    expect(isBuiltIn("Dashed")).toBe(false);
    const all = [
      { name: "Continuous", description: "" },
      { name: "Dashed", description: "" },
    ];
    expect(visibleLinetypes(all, ["DASHED"]).map((l) => l.name)).toEqual(["Continuous"]);
    expect(scalesFromVars({ LTSCALE: 2, CELTSCALE: -1 })).toEqual({ globalScale: 2, objectScale: 1 });
  });
});

describe("the current color", () => {
  it("is read from CECOLOR and CECOLOR_RGB", () => {
    expect(currentColorFromVars({ CECOLOR: 256 })).toEqual({ kind: "byLayer" });
    expect(currentColorFromVars({ CECOLOR: 0 })).toEqual({ kind: "byBlock" });
    expect(currentColorFromVars({ CECOLOR: 3 })).toEqual({ kind: "index", value: 3 });
    expect(currentColorFromVars({ CECOLOR: 7, CECOLOR_RGB: 0x336699 })).toEqual({
      kind: "rgb",
      value: "#336699",
    });
    expect(currentColorFromVars({})).toEqual({ kind: "byLayer" });
  });
});
