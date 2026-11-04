import { describe, expect, it } from "vitest";
import { prompt } from "../../../test/engine.ts";
import {
  acceptsDynamicInput,
  composeEntry,
  type DynContext,
  dynFields,
  formatLive,
  isRawEntry,
  liveValues,
  nextField,
  normalizeDegrees,
  placeBubble,
  separatorTarget,
} from "./model.ts";

const POINTER: DynContext = { base: null, cartesian: false, absolute: false };
const POLAR: DynContext = { base: { x: 1, y: 1 }, cartesian: false, absolute: false };

describe("dynamic input fields", () => {
  it("shows X and Y without a base point and distance and angle with one", () => {
    expect(dynFields(POINTER)).toEqual(["x", "y"]);
    expect(dynFields(POLAR)).toEqual(["distance", "angle"]);
    expect(dynFields({ ...POLAR, cartesian: true })).toEqual(["x", "y"]);
  });

  it("cycles the fields with Tab and Shift+Tab", () => {
    const fields = dynFields(POLAR);
    expect(nextField(fields, "distance")).toBe("angle");
    expect(nextField(fields, "angle")).toBe("distance");
    expect(nextField(fields, "distance", true)).toBe("angle");
    expect(nextField(fields, "x")).toBe("distance");
    expect(nextField([], "x")).toBe("x");
  });

  it("moves to the next field on the separators the desktop uses", () => {
    expect(separatorTarget("x", ",")).toBe("y");
    expect(separatorTarget("distance", "<")).toBe("angle");
    expect(separatorTarget("y", ",")).toBeNull();
    expect(separatorTarget("distance", "5")).toBeNull();
  });

  it("only appears for prompts that take a point", () => {
    expect(acceptsDynamicInput(null)).toBe(false);
    expect(acceptsDynamicInput(prompt("LINE", "Specify first point").active)).toBe(true);
    expect(acceptsDynamicInput(prompt("TEXT", "Enter text", { text: true, point: false }).active)).toBe(
      false,
    );
    expect(acceptsDynamicInput(prompt("ERASE", "Select objects", { point: false }).active)).toBe(false);
  });
});

describe("dynamic input math", () => {
  it("measures distance and angle from the base point", () => {
    const live = liveValues(POLAR, { x: 1 + 3, y: 1 + 3 });
    expect(live.distance).toBeCloseTo(Math.hypot(3, 3));
    expect(live.angle).toBeCloseTo(45);
    expect(liveValues(POLAR, { x: 1, y: 0 }).angle).toBeCloseTo(270);
    expect(liveValues(POLAR, { x: 1, y: 1 })).toMatchObject({ distance: 0, angle: 0 });
  });

  it("shows relative or absolute X and Y", () => {
    const rel = liveValues({ ...POLAR, cartesian: true }, { x: 4, y: -1 });
    expect([rel.x, rel.y]).toEqual([3, -2]);
    const abs = liveValues({ ...POLAR, cartesian: true, absolute: true }, { x: 4, y: -1 });
    expect([abs.x, abs.y]).toEqual([4, -1]);
    expect(liveValues(POINTER, { x: 7, y: 8 })).toMatchObject({ x: 7, y: 8 });
  });

  it("normalizes angles to [0, 360)", () => {
    expect(normalizeDegrees(-90)).toBe(270);
    expect(normalizeDegrees(720)).toBe(0);
    expect(normalizeDegrees(359.9999999999)).toBe(0);
    expect(normalizeDegrees(-0)).toBe(0);
  });

  it("formats live values as the fields show them", () => {
    expect(formatLive("distance", 10)).toBe("10.0000");
    expect(formatLive("x", -0.00001)).toBe("0.0000");
    expect(formatLive("angle", 44.6)).toBe("45");
    expect(formatLive("angle", 359.7)).toBe("0");
    expect(formatLive("y", Number.NaN)).toBe("");
  });
});

describe("dynamic input entries", () => {
  const live = { x: 3.25, y: -1.5, distance: 7.123456789, angle: 30 };

  it("sends nothing when nothing was typed", () => {
    expect(composeEntry(POLAR, {}, live)).toBeNull();
    expect(composeEntry(POLAR, { distance: "  " }, live)).toBeNull();
  });

  it("writes typed distance and angle as a relative polar point", () => {
    expect(composeEntry(POLAR, { distance: "10", angle: "45" }, live)).toBe("@10<45");
    expect(composeEntry({ ...POLAR, absolute: true }, { distance: "10", angle: "45" }, live)).toBe("10<45");
    // The angle alone keeps the live distance.
    expect(composeEntry(POLAR, { angle: "90" }, live)).toBe("@7.12345679<90");
  });

  it("sends a distance alone as direct distance entry", () => {
    expect(composeEntry(POLAR, { distance: "12.5" }, live)).toBe("12.5");
  });

  it("writes pointer input and Cartesian offsets", () => {
    expect(composeEntry(POINTER, { x: "10", y: "20" }, live)).toBe("10,20");
    expect(composeEntry(POINTER, { x: "10" }, live)).toBe("10,-1.5");
    expect(composeEntry({ ...POLAR, cartesian: true }, { x: "5", y: "0" }, live)).toBe("@5,0");
    expect(composeEntry({ ...POLAR, cartesian: true, absolute: true }, { y: "2" }, live)).toBe("3.25,2");
  });

  it("passes keywords and whole coordinates through as typed", () => {
    expect(isRawEntry("C")).toBe(true);
    expect(isRawEntry("_close")).toBe(true);
    expect(isRawEntry("@3,4")).toBe(true);
    expect(isRawEntry("#1,2")).toBe(true);
    expect(isRawEntry("-5.5")).toBe(false);
    expect(isRawEntry("5'6\"")).toBe(false);
    expect(composeEntry(POLAR, { distance: "C" }, live)).toBe("C");
    expect(composeEntry(POINTER, { x: "@3,4" }, live)).toBe("@3,4");
  });
});

describe("dynamic input placement", () => {
  const bubble = { width: 200, height: 50 };
  const area = { width: 800, height: 600 };

  it("sits below and to the right of the pointer when there is room", () => {
    expect(placeBubble({ x: 100, y: 100 }, bubble, area)).toEqual({ x: 118, y: 118 });
  });

  it("flips to the left near the right edge and above near the bottom edge", () => {
    expect(placeBubble({ x: 788, y: 100 }, bubble, area)).toEqual({ x: 570, y: 118 });
    expect(placeBubble({ x: 100, y: 590 }, bubble, area)).toEqual({ x: 118, y: 522 });
  });

  it("stays inside a canvas too small to flip in", () => {
    expect(placeBubble({ x: 150, y: 30 }, bubble, { width: 300, height: 70 })).toEqual({ x: 4, y: 4 });
    expect(placeBubble({ x: 250, y: 30 }, bubble, { width: 300, height: 600 })).toEqual({ x: 32, y: 48 });
    expect(placeBubble({ x: 10, y: 10 }, bubble, { width: 100, height: 40 })).toEqual({ x: 4, y: 4 });
  });
});
