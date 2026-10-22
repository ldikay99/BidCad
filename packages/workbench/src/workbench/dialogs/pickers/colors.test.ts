import { describe, expect, it } from "vitest";
import { colorParam, hexFromRgb, paletteRows, rgbFromHex, sameColor } from "./colors.ts";

describe("colour parameters", () => {
  it("maps every kind of colour to what the engine parses", () => {
    expect(colorParam({ kind: "byLayer" })).toBe("ByLayer");
    expect(colorParam({ kind: "byBlock" })).toBe("ByBlock");
    expect(colorParam({ kind: "index", value: 1 })).toBe(1);
    expect(colorParam({ kind: "rgb", value: "#ff8000" })).toBe("#ff8000");
  });

  it("compares colours by kind and value, ignoring the case of hex digits", () => {
    expect(sameColor({ kind: "index", value: 3 }, { kind: "index", value: 3 })).toBe(true);
    expect(sameColor({ kind: "index", value: 3 }, { kind: "index", value: 4 })).toBe(false);
    expect(sameColor({ kind: "rgb", value: "#AABBCC" }, { kind: "rgb", value: "#aabbcc" })).toBe(true);
    expect(sameColor({ kind: "byLayer" }, { kind: "byBlock" })).toBe(false);
  });
});

describe("palette", () => {
  it("holds the 240 main colours exactly once, 24 per row", () => {
    const rows = paletteRows();
    expect(rows).toHaveLength(10);
    const all = rows.flat();
    expect(rows.every((r) => r.length === 24)).toBe(true);
    expect(new Set(all).size).toBe(240);
    expect(Math.min(...all)).toBe(10);
    expect(Math.max(...all)).toBe(249);
  });
});

describe("hex", () => {
  it("round trips and rejects other text", () => {
    expect(hexFromRgb(255, 128, 0)).toBe("#ff8000");
    expect(hexFromRgb(-5, 300, 12.4)).toBe("#00ff0c");
    expect(rgbFromHex("#FF8000")).toEqual([255, 128, 0]);
    expect(rgbFromHex("ff8000")).toEqual([255, 128, 0]);
    expect(rgbFromHex("#ff80")).toBeNull();
    expect(rgbFromHex("red")).toBeNull();
  });
});
