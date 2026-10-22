import type { JsonValue } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import {
  coordinate,
  degrees,
  formatNumber,
  fromCommon,
  geometryFields,
  parseNumber,
  parseObjects,
  shared,
} from "./model.ts";

/** What `properties` answers for a circle and a line (taken from the real engine). */
const ANSWER: JsonValue = {
  count: 2,
  objects: [
    {
      area: 314.1592653589793,
      bounds: [
        [40, 15],
        [60, 35],
      ],
      circumference: 62.83185307179586,
      color: "ByLayer",
      diameter: 20,
      geometry: { center: { x: 50, y: 25, z: 0 }, radius: 10, type: "circle" },
      handle: "100",
      layer: "0",
      linetype: "ByLayer",
      lineweight: "ByLayer",
      ltscale: 1,
      transparency: "ByLayer",
      type: "Circle",
      visible: true,
    },
    {
      angle: 0,
      bounds: [
        [0, 0],
        [100, 0],
      ],
      color: "Red",
      geometry: { a: { x: 0, y: 0, z: 0 }, b: { x: 100, y: 0, z: 0 }, type: "line" },
      handle: "101",
      layer: "Walls",
      length: 100,
      linetype: "ByLayer",
      lineweight: "0.25 mm",
      ltscale: 1,
      transparency: 40,
      type: "Line",
      visible: true,
    },
  ],
};

describe("shared values and 'varies'", () => {
  it("has the one value every object shares", () => {
    expect(shared(["0", "0", "0"])).toEqual({ kind: "same", value: "0" });
    expect(shared([40])).toEqual({ kind: "same", value: 40 });
  });

  it("varies as soon as two objects differ", () => {
    expect(shared(["0", "Walls"])).toEqual({ kind: "varies" });
    expect(shared(["0", "0", "Walls"])).toEqual({ kind: "varies" });
  });

  it("has nothing for no objects", () => {
    expect(shared([])).toEqual({ kind: "none" });
  });

  it("reads the engine's common properties: null means the objects differ", () => {
    expect(fromCommon("0", 3)).toEqual({ kind: "same", value: "0" });
    expect(fromCommon(null, 3)).toEqual({ kind: "varies" });
    expect(fromCommon(null, 0)).toEqual({ kind: "none" });
    expect(fromCommon(0, 2)).toEqual({ kind: "same", value: 0 });
  });
});

describe("parseObjects", () => {
  const objects = parseObjects(ANSWER);

  it("reads what the engine described", () => {
    expect(objects.map((o) => [o.handle, o.type, o.layer])).toEqual([
      ["100", "Circle", "0"],
      ["101", "Line", "Walls"],
    ]);
    expect(objects[0]?.derived).toMatchObject({ diameter: 20, area: 314.1592653589793 });
    expect(objects[1]?.bounds).toEqual([
      [0, 0],
      [100, 0],
    ]);
  });

  it("writes transparency as text so ByLayer and percentages compare alike", () => {
    expect(objects.map((o) => o.transparency)).toEqual(["ByLayer", "40"]);
    expect(shared(objects.map((o) => o.transparency))).toEqual({ kind: "varies" });
  });

  it("skips what is not an object and never throws on odd data", () => {
    expect(parseObjects(null)).toEqual([]);
    expect(parseObjects({ objects: "nope" })).toEqual([]);
    expect(parseObjects({ objects: [1, null, { handle: 5 }, { handle: "A", type: "Line" }] })).toHaveLength(
      1,
    );
    expect(parseObjects(undefined)).toEqual([]);
  });
});

describe("per-kind fields", () => {
  const [circle, line] = parseObjects(ANSWER);

  it("shows and edits the circle's centre, radius, diameter, circumference and area", () => {
    if (circle === undefined) throw new Error("no circle");
    const fields = geometryFields("Circle");
    expect(fields.map((f) => [f.key, f.param])).toEqual([
      ["Center", "center"],
      ["Radius", "radius"],
      ["Diameter", "diameter"],
      ["Circumference", "circumference"],
      ["Area", "area"],
    ]);
    expect(fields.map((f) => f.read(circle))).toEqual([
      "50, 25",
      10,
      20,
      62.83185307179586,
      314.1592653589793,
    ]);
  });

  it("shows and edits the line's ends, length and angle", () => {
    if (line === undefined) throw new Error("no line");
    expect(geometryFields("Line").map((f) => f.read(line))).toEqual(["0, 0", "100, 0", 100, 0]);
  });

  it("shows an arc's angles in degrees (the engine stores radians) and its derived values read-only", () => {
    const [arc] = parseObjects({
      objects: [
        {
          handle: "1",
          type: "Arc",
          arcLength: 7.85,
          totalAngle: 90,
          geometry: { center: { x: 0, y: 0, z: 0 }, radius: 5, start: 0, end: Math.PI / 2 },
        },
      ],
    });
    if (arc === undefined) throw new Error("no arc");
    const fields = geometryFields("Arc");
    const by = Object.fromEntries(fields.map((f) => [f.key, f]));
    expect(by["End angle"]?.read(arc)).toBeCloseTo(90, 9);
    expect(by["End angle"]?.param).toBe("endAngle");
    expect(by["Arc length"]?.param).toBeUndefined();
    expect(by["Total angle"]?.read(arc)).toBe(90);
  });

  it("leaves out a field the object does not have", () => {
    const [text] = parseObjects({
      objects: [{ handle: "1", type: "Text", geometry: { value: "Hi", height: 2 } }],
    });
    if (text === undefined) throw new Error("no text");
    const present = geometryFields("Text").filter((f) => f.read(text) !== undefined);
    expect(present.map((f) => f.key)).toEqual(["Text", "Height"]);
  });

  it("has no per-kind fields for kinds it does not know (the general ones still show)", () => {
    expect(geometryFields("Hatch")).toEqual([]);
  });

  it("makes a polyline's closed flag editable and its length read-only", () => {
    const fields = geometryFields("Polyline");
    expect(fields.find((f) => f.key === "Closed")?.param).toBe("closed");
    expect(fields.find((f) => f.key === "Length")?.param).toBeUndefined();
  });
});

describe("numbers", () => {
  it("reads plain numbers with a point or a comma, and nothing else", () => {
    expect(parseNumber("12.5")).toBe(12.5);
    expect(parseNumber(" 12,5 ")).toBe(12.5);
    expect(parseNumber("-3")).toBe(-3);
    expect(parseNumber("1e3")).toBe(1000);
    for (const bad of ["", "abc", "1,2,3", "12 mm", "NaN", "Infinity", "0x10"]) {
      expect(parseNumber(bad), bad).toBeUndefined();
    }
  });

  it("formats with the language's decimal separator and no grouping, and rounds noise to zero", () => {
    expect(formatNumber(1234.5, "en")).toBe("1234.5");
    expect(formatNumber(1234.5, "es")).toBe("1234,5");
    expect(formatNumber(3.061616997868383e-16, "en")).toBe("0");
    expect(formatNumber(0.1 + 0.2, "en")).toBe("0.3");
  });

  it("writes coordinates the way the engine reads them: a point, never a comma", () => {
    expect(coordinate(0.5)).toBe("0.5");
    expect(coordinate(-0)).toBe("0");
    expect(coordinate(1.23456789)).toBe("1.234568");
  });

  it("converts radians to degrees", () => {
    expect(degrees(Math.PI)).toBe(180);
  });
});
