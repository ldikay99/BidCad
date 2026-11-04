import { describe, expect, it } from "vitest";
import {
  BY_BLOCK,
  BY_LAYER,
  colorsEqual,
  colorToCss,
  colorToRgb,
  generatedIndex,
  hslToRgb,
  hsvToRgb,
  INDEX_COLOR_COUNT,
  indexColor,
  indexColorRgb,
  indexGridRows,
  isColorValue,
  isIndexColor,
  parseHex,
  readableOn,
  rgbColor,
  rgbToHex,
  rgbToHsl,
  rgbToHsv,
  standardColorName,
} from "./colorModel.ts";
import { DEFAULT_COLOR_PICKER_LABELS, describeColor, describeIndex, resolveLabels } from "./labels.ts";

const hex = (index: number) => rgbToHex(indexColorRgb(index));

describe("index palette", () => {
  it("has 255 slots, all valid bytes", () => {
    expect(INDEX_COLOR_COUNT).toBe(255);
    for (let i = 1; i <= 255; i += 1) {
      const { r, g, b } = indexColorRgb(i);
      for (const channel of [r, g, b]) {
        expect(Number.isInteger(channel), `slot ${i}`).toBe(true);
        expect(channel).toBeGreaterThanOrEqual(0);
        expect(channel).toBeLessThanOrEqual(255);
      }
    }
  });

  it("defines the nine standard colours", () => {
    expect([1, 2, 3, 4, 5, 6, 7, 8, 9].map(hex)).toEqual([
      "#FF0000",
      "#FFFF00",
      "#00FF00",
      "#00FFFF",
      "#0000FF",
      "#FF00FF",
      "#FFFFFF",
      "#808080",
      "#C0C0C0",
    ]);
  });

  it("generates the tones of the first hue as full, half-saturation and darker steps", () => {
    expect([10, 11, 12, 13, 14, 15, 16, 17, 18, 19].map(hex)).toEqual([
      "#FF0000",
      "#FF7F7F",
      "#A50000",
      "#A55252",
      "#7F0000",
      "#7F3F3F",
      "#4C0000",
      "#4C2626",
      "#260000",
      "#261313",
    ]);
  });

  it("walks the hues in 15 degree steps", () => {
    expect(hex(20)).toBe("#FF3F00");
    expect(hex(30)).toBe("#FF7F00");
    expect(hex(50)).toBe("#FFFF00");
    expect(hex(90)).toBe("#00FF00");
    expect(hex(130)).toBe("#00FFFF");
    expect(hex(170)).toBe("#0000FF");
    expect(hex(210)).toBe("#FF00FF");
    expect(hex(240)).toBe("#FF003F");
  });

  it("ends with the grey ramp", () => {
    expect([250, 251, 252, 253, 254, 255].map(hex)).toEqual([
      "#333333",
      "#505050",
      "#696969",
      "#828282",
      "#BEBEBE",
      "#FFFFFF",
    ]);
  });

  it("answers the standard white for a slot out of range, never throws", () => {
    for (const bad of [0, -1, 256, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(rgbToHex(indexColorRgb(bad))).toBe("#FFFFFF");
      expect(isIndexColor(bad)).toBe(false);
    }
  });

  it("lays the generated range out in complete grids whatever the column count", () => {
    for (const columns of [24, 12, 8, 6]) {
      const rows = indexGridRows(columns);
      expect(rows.length).toBe((24 / columns) * 10);
      const slots = rows.flat();
      expect(slots.length).toBe(240);
      expect(new Set(slots).size).toBe(240);
      expect(Math.min(...slots)).toBe(10);
      expect(Math.max(...slots)).toBe(249);
      expect(rows.every((row) => row.length === columns)).toBe(true);
    }
    // 24 columns: a column is one hue, a row is one tone.
    expect(indexGridRows(24)[0]?.[0]).toBe(generatedIndex(0, 0));
    expect(indexGridRows(24)[1]?.[0]).toBe(11);
    expect(indexGridRows(24)[0]?.[1]).toBe(20);
    // An unsupported column count falls back to the wide layout.
    expect(indexGridRows(7)[0]?.length).toBe(24);
  });

  it("names the standard colours and describes the rest by number", () => {
    expect(standardColorName(1)).toBe("Red");
    expect(standardColorName(9)).toBe("Light grey");
    expect(standardColorName(10)).toBeNull();
    expect(describeIndex(1, DEFAULT_COLOR_PICKER_LABELS)).toBe("Index 1, Red");
    expect(describeIndex(20, DEFAULT_COLOR_PICKER_LABELS)).toBe("Index 20");
  });
});

describe("conversions", () => {
  it("round-trips every grey and a coarse sweep of RGB through HSV and HSL", () => {
    for (let r = 0; r < 256; r += 15) {
      for (let g = 0; g < 256; g += 15) {
        for (let b = 0; b < 256; b += 15) {
          expect(hsvToRgb(rgbToHsv({ r, g, b })), `hsv ${r},${g},${b}`).toEqual({ r, g, b });
          expect(hslToRgb(rgbToHsl({ r, g, b })), `hsl ${r},${g},${b}`).toEqual({ r, g, b });
        }
      }
    }
    for (let v = 0; v < 256; v += 1) {
      expect(hsvToRgb(rgbToHsv({ r: v, g: v, b: v }))).toEqual({ r: v, g: v, b: v });
    }
  });

  it("converts known colours", () => {
    expect(rgbToHsv({ r: 255, g: 0, b: 0 })).toEqual({ h: 0, s: 1, v: 1 });
    expect(rgbToHsv({ r: 0, g: 255, b: 0 }).h).toBe(120);
    expect(rgbToHsv({ r: 0, g: 0, b: 255 }).h).toBe(240);
    expect(rgbToHsl({ r: 255, g: 255, b: 255 })).toEqual({ h: 0, s: 0, l: 1 });
    expect(hslToRgb({ h: 210, s: 1, l: 0.5 })).toEqual({ r: 0, g: 128, b: 255 });
  });

  it("parses and prints hex", () => {
    expect(parseHex("#1a2B3c")).toEqual({ r: 0x1a, g: 0x2b, b: 0x3c });
    expect(parseHex("1a2b3c")).toEqual({ r: 0x1a, g: 0x2b, b: 0x3c });
    expect(parseHex("#abc")).toEqual({ r: 0xaa, g: 0xbb, b: 0xcc });
    expect(parseHex(" #FFF ")).toEqual({ r: 255, g: 255, b: 255 });
    for (const bad of ["", "#", "#12", "#12345", "#1234567", "#ggg", "red", "#12 34 56"]) {
      expect(parseHex(bad), bad).toBeNull();
    }
    expect(rgbToHex({ r: 0, g: 10, b: 255 })).toBe("#000AFF");
    expect(rgbToHex({ r: -5, g: 300, b: Number.NaN })).toBe("#00FF00");
  });

  it("picks black or white text for readability", () => {
    expect(readableOn({ r: 255, g: 255, b: 0 })).toBe("#000000");
    expect(readableOn({ r: 0, g: 0, b: 160 })).toBe("#ffffff");
  });
});

describe("colour values", () => {
  it("compares by kind and content", () => {
    expect(colorsEqual(indexColor(1), indexColor(1))).toBe(true);
    expect(colorsEqual(indexColor(1), indexColor(2))).toBe(false);
    expect(colorsEqual(rgbColor({ r: 1, g: 2, b: 3 }), rgbColor({ r: 1, g: 2, b: 3 }))).toBe(true);
    expect(colorsEqual(rgbColor({ r: 1, g: 2, b: 3 }), rgbColor({ r: 1, g: 2, b: 4 }))).toBe(false);
    expect(colorsEqual(BY_LAYER, BY_LAYER)).toBe(true);
    expect(colorsEqual(BY_LAYER, BY_BLOCK)).toBe(false);
    expect(colorsEqual(indexColor(7), rgbColor({ r: 255, g: 255, b: 255 }))).toBe(false);
  });

  it("clamps constructed values", () => {
    expect(rgbColor({ r: 300, g: -2, b: 12.6 })).toEqual({ kind: "rgb", r: 255, g: 0, b: 13 });
    expect(indexColor(999)).toEqual({ kind: "index", index: 7 });
  });

  it("resolves ByLayer and ByBlock only when told what they resolve to", () => {
    expect(colorToRgb(BY_LAYER)).toBeNull();
    expect(colorToCss(BY_BLOCK)).toBeNull();
    expect(colorToCss(BY_LAYER, indexColor(1))).toBe("#FF0000");
    expect(colorToCss(BY_LAYER, BY_BLOCK)).toBeNull();
    expect(colorToCss(rgbColor({ r: 1, g: 2, b: 3 }))).toBe("#010203");
  });

  it("validates hostile input", () => {
    expect(isColorValue({ kind: "index", index: 5 })).toBe(true);
    expect(isColorValue({ kind: "rgb", r: 0, g: 255, b: 3 })).toBe(true);
    expect(isColorValue({ kind: "bylayer" })).toBe(true);
    for (const bad of [
      null,
      undefined,
      "red",
      42,
      {},
      { kind: "index", index: 0 },
      { kind: "index", index: 256 },
      { kind: "index", index: "5" },
      { kind: "rgb", r: 256, g: 0, b: 0 },
      { kind: "rgb", r: 1.5, g: 0, b: 0 },
      { kind: "rgb", r: 0, g: 0 },
      { kind: "other" },
    ]) {
      expect(isColorValue(bad), JSON.stringify(bad)).toBe(false);
    }
  });

  it("describes values for assistive technology and merges partial labels", () => {
    const labels = resolveLabels({ byLayer: "PorCapa", names: { red: "Rojo" } as never });
    expect(describeColor(BY_LAYER, labels)).toBe("PorCapa");
    expect(describeColor(indexColor(1), labels)).toBe("Index 1, Rojo");
    expect(describeColor(indexColor(2), labels)).toBe("Index 2, Yellow");
    expect(describeColor(rgbColor({ r: 12, g: 34, b: 56 }), labels)).toBe(
      "Red 12, green 34, blue 56 (#0C2238)",
    );
    expect(resolveLabels()).toBe(DEFAULT_COLOR_PICKER_LABELS);
  });
});
