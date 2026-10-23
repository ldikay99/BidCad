import { describe, expect, it } from "vitest";
import {
  type Boundary,
  createCommand,
  createParams,
  DEFAULT_SETTINGS,
  editParams,
  GRADIENT_PRESETS,
  gradientName,
  type HatchSettings,
  hatchesFromProperties,
  patternsFromEngine,
  settingsFromHatch,
  settingsFromVars,
  swatchLines,
  swatchSize,
} from "./model.ts";

const BOUNDARY: Boundary = { points: [[5, 5]], handles: [] };

describe("settingsFromVars", () => {
  it("takes the drawing's pattern, scale and angle", () => {
    expect(settingsFromVars({ HPNAME: "brick", HPSCALE: 2.5, HPANG: 30 })).toMatchObject({
      pattern: "BRICK",
      scale: 2.5,
      angle: 30,
    });
  });

  it("falls back to the defaults when a variable is missing or unusable", () => {
    expect(settingsFromVars({})).toEqual(DEFAULT_SETTINGS);
    expect(settingsFromVars({ HPSCALE: 0, HPNAME: "" }).scale).toBe(1);
    expect(settingsFromVars({ HPNAME: "" }).pattern).toBe("ANSI31");
  });
});

describe("createParams", () => {
  it("maps a pattern hatch picked by point to the hatch command", () => {
    const settings: HatchSettings = { ...DEFAULT_SETTINGS, pattern: "ANSI31", scale: 2, angle: 45 };
    expect(createCommand(settings)).toBe("hatch");
    expect(createParams(settings, BOUNDARY)).toEqual({
      points: [[5, 5]],
      associative: true,
      separate: false,
      style: "normal",
      originMode: "current",
      pattern: "ANSI31",
      scale: 2,
      angle: 45,
    });
  });

  it("sends points and objects together, and leaves out what is empty", () => {
    const params = createParams(DEFAULT_SETTINGS, { points: [[1, 2]], handles: ["2A", "2B"] });
    expect(params.points).toEqual([[1, 2]]);
    expect(params.handles).toEqual(["2A", "2B"]);
    expect(createParams(DEFAULT_SETTINGS, { points: [], handles: ["2A"] })).not.toHaveProperty("points");
  });

  it("maps a gradient to the gradient command with its colours", () => {
    const settings: HatchSettings = {
      ...DEFAULT_SETTINGS,
      fill: "gradient",
      gradientShape: "CYLINDER",
      gradientInverted: true,
      color1: { kind: "index", value: 1 },
      color2: { kind: "rgb", value: "#112233" },
      gradientAngle: 15,
      centered: false,
      associative: false,
      island: "outer",
      separate: true,
    };
    expect(createCommand(settings)).toBe("gradient");
    expect(createParams(settings, BOUNDARY)).toEqual({
      points: [[5, 5]],
      associative: false,
      separate: true,
      style: "outer",
      originMode: "current",
      name: "INVCYLINDER",
      color1: "1",
      color2: "#112233",
      angle: 15,
      centered: false,
    });
  });

  it("names the inverted shapes as the engine does", () => {
    expect(gradientName("LINEAR", false)).toBe("LINEAR");
    expect(gradientName("SPHERICAL", true)).toBe("INVSPHERICAL");
  });

  it("offers presets of two colours each", () => {
    expect(GRADIENT_PRESETS.length).toBeGreaterThanOrEqual(4);
    for (const p of GRADIENT_PRESETS) expect(p.color1).not.toEqual(p.color2);
  });
});

describe("hatches being edited", () => {
  const answer = {
    count: 2,
    objects: [
      { handle: "30", type: "Line", geometry: {} },
      {
        handle: "31",
        type: "Hatch",
        geometry: {
          pattern: "ANSI31",
          solid: false,
          scale: 2,
          angle: Math.PI / 2,
          associative: true,
          style: 1,
          gradient: null,
        },
      },
      {
        handle: "32",
        type: "Hatch",
        geometry: {
          pattern: "SOLID",
          solid: true,
          scale: 1,
          angle: 0,
          associative: false,
          style: 0,
          gradient: {
            name: "INVCURVED",
            color1: { kind: "index", value: 3 },
            color2: { kind: "true", value: [16, 32, 48] },
            angle: Math.PI,
            centered: false,
          },
        },
      },
    ],
  };

  it("reads only the hatches, with angles in degrees", () => {
    const [pattern, gradient, ...rest] = hatchesFromProperties(answer);
    expect(rest).toEqual([]);
    expect(pattern).toMatchObject({
      handle: "31",
      pattern: "ANSI31",
      scale: 2,
      angle: 90,
      island: "outer",
      gradient: null,
    });
    expect(gradient?.gradient).toEqual({
      shape: "CURVED",
      inverted: true,
      color1: { kind: "index", value: 3 },
      color2: { kind: "rgb", value: "#102030" },
      angle: 180,
      centered: false,
    });
  });

  it("sends only what changed to hatchedit", () => {
    const first = hatchesFromProperties(answer)[0];
    if (first === undefined) throw new Error("no hatch");
    const before = settingsFromHatch(first, DEFAULT_SETTINGS);
    expect(editParams(before, before, ["31"])).toBeNull();
    expect(editParams({ ...before, scale: 4, angle: 10 }, before, ["31"])).toEqual({
      handles: ["31"],
      scale: 4,
      angle: 10,
    });
    expect(editParams({ ...before, pattern: "BRICK", island: "ignore" }, before, ["31", "32"])).toEqual({
      handles: ["31", "32"],
      pattern: "BRICK",
      style: "ignore",
    });
  });

  it("turns a pattern into a gradient with the gradient parameter", () => {
    const first = hatchesFromProperties(answer)[0];
    if (first === undefined) throw new Error("no hatch");
    const before = settingsFromHatch(first, DEFAULT_SETTINGS);
    const params = editParams({ ...before, fill: "gradient" }, before, ["31"]);
    expect(params?.gradient).toMatchObject({ name: "LINEAR", color1: "5", color2: "7" });
  });
});

describe("patternsFromEngine", () => {
  it("lists the built-in patterns by name, then the loaded ones, with SOLID first when missing", () => {
    const list = patternsFromEngine({
      standard: ["ANSI31", "BRICK"],
      user: [{ name: "mine", description: "Mine", families: 2 }],
    });
    expect(list.map((p) => p.name)).toEqual(["SOLID", "ANSI31", "BRICK", "MINE"]);
    expect(list.find((p) => p.name === "MINE")).toMatchObject({ user: true, description: "Mine" });
    expect(list.find((p) => p.name === "ANSI31")?.lines).toBeUndefined();
  });

  it("reads the line families when the engine gives them", () => {
    const list = patternsFromEngine({
      standard: [
        { name: "SOLID", description: "Solid fill" },
        {
          name: "ANSI31",
          description: "Iron",
          lines: [{ angle: 45, origin: [0, 0], delta: [0, 0.125], dashes: [] }],
        },
      ],
    });
    expect(list.map((p) => p.name)).toEqual(["SOLID", "ANSI31"]);
    expect(list[1]?.lines).toEqual([{ angle: 45, origin: [0, 0], delta: [0, 0.125], dashes: [] }]);
    expect(list[0]?.lines).toEqual([]);
  });
});

describe("swatches", () => {
  const ANSI31 = [{ angle: 45, origin: [0, 0] as const, delta: [0, 0.125] as const, dashes: [] }];

  it("draws parallel lines at the family's angle across the square", () => {
    const size = swatchSize(ANSI31);
    expect(size).toBeCloseTo(1, 6);
    const lines = swatchLines(ANSI31, size);
    // Seven to nine lines of a 1/8 spacing cross a square of side 1 at 45 degrees (the diagonal is 1.41 wide).
    expect(lines.length).toBeGreaterThan(8);
    expect(lines.length).toBeLessThan(16);
    for (const l of lines) {
      const angle = (Math.atan2(l.y2 - l.y1, l.x2 - l.x1) * 180) / Math.PI;
      expect(angle).toBeCloseTo(45, 6);
    }
  });

  it("keeps the lines of a crossed pattern in both directions and leaves out degenerate families", () => {
    const lines = swatchLines(
      [
        { angle: 0, origin: [0, 0], delta: [0, 0.25], dashes: [] },
        { angle: 90, origin: [0, 0], delta: [0, 0.25], dashes: [0.1, -0.1] },
        { angle: 0, origin: [0, 0], delta: [0, 0], dashes: [] },
      ],
      1,
    );
    expect(lines.some((l) => l.dashes.length === 2)).toBe(true);
    expect(lines.filter((l) => l.dashes.length === 0).every((l) => Math.abs(l.y1 - l.y2) < 1e-9)).toBe(true);
    expect(lines.length).toBeLessThanOrEqual(2 * 48);
  });

  it("never draws more than a swatch can hold", () => {
    const dense = swatchLines([{ angle: 10, origin: [0, 0], delta: [0, 1e-6], dashes: [] }], 1);
    expect(dense.length).toBeLessThanOrEqual(48);
    expect(swatchLines([{ angle: 0, origin: [0, 0], delta: [0, Number.NaN], dashes: [] }], 1)).toEqual([]);
    expect(swatchSize([])).toBe(1);
  });
});
