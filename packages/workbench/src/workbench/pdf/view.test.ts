import { describe, expect, it } from "vitest";
import { clamp, FIT, fitted, MAX_ZOOM, pictureSide, zoomAt } from "./view.ts";

const BOX = { width: 800, height: 600 };
const SHEET = { width: 750, height: 500 };

describe("the large view", () => {
  it("fits a sheet whole, whatever its shape", () => {
    const wide = fitted(BOX, { width: 36, height: 24 });
    expect(wide.width).toBeCloseTo(768);
    expect(wide.height).toBeCloseTo(512);
    const tall = fitted(BOX, { width: 24, height: 36 });
    expect(tall.height).toBeCloseTo(576);
    expect(fitted({ width: 0, height: 0 }, { width: 36, height: 24 })).toEqual({ width: 0, height: 0 });
  });

  it("zooms about the point under the pointer", () => {
    const view = zoomAt(FIT, 2, 100, 50, BOX, SHEET);
    expect(view).toEqual({ zoom: 2, x: -100, y: -50 });
  });

  it("stays between whole and the largest zoom, and never leaves the view", () => {
    expect(zoomAt(FIT, 0.5, 10, 10, BOX, SHEET)).toEqual(FIT);
    expect(zoomAt(FIT, 1000, 0, 0, BOX, SHEET).zoom).toBe(MAX_ZOOM);
    const far = clamp({ zoom: 2, x: 9999, y: -9999 }, BOX, SHEET);
    expect(far).toEqual({ zoom: 2, x: 430, y: -260 });
  });

  it("asks for a sharp enough picture, in a few steps", () => {
    expect(pictureSide(SHEET, 1, 1)).toBe(1024);
    expect(pictureSide(SHEET, 1, 2)).toBe(1600);
    expect(pictureSide(SHEET, 12, 2)).toBe(4096);
  });
});
