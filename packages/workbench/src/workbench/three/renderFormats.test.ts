import { describe, expect, it } from "vitest";
import {
  canTurn,
  fits,
  heightOverView,
  largestFit,
  pixels,
  proportion,
  resolutionOf,
  resolutionsFor,
  type ShapeChoice,
  type ShapeId,
  tallerThanView,
} from "./renderFormats.ts";

const of = (shape: ShapeId, turned = false, view: ShapeChoice["view"] = null): ShapeChoice => ({
  shape,
  turned,
  custom: { width: 1234, height: 567 },
  view,
});

const GB = 2 ** 30;

describe("picture shapes and sizes", () => {
  it("makes the pixels from the short side, whichever way the shape lies", () => {
    expect(pixels(of("wide"), "s360")).toEqual({ width: 640, height: 360 });
    expect(pixels(of("wide"), "s720")).toEqual({ width: 1280, height: 720 });
    expect(pixels(of("wide"), "s2160")).toEqual({ width: 3840, height: 2160 });
    expect(pixels(of("wide", true), "s1080")).toEqual({ width: 1080, height: 1920 });
    expect(pixels(of("portrait"), "s1080")).toEqual({ width: 1080, height: 1350 });
    expect(pixels(of("portrait", true), "s1080")).toEqual({ width: 1350, height: 1080 });
    expect(pixels(of("square", true), "s1440")).toEqual({ width: 1440, height: 1440 });
    expect(pixels(of("classic", true), "s720")).toEqual({ width: 720, height: 960 });
    expect(pixels(of("photo"), "s720")).toEqual({ width: 1080, height: 720 });
    expect(pixels(of("cinema"), "s1080")).toEqual({ width: 2520, height: 1080 });
  });

  it("makes paper from dots per inch, both ways round", () => {
    expect(pixels(of("a4"), "d300")).toEqual({ width: 3508, height: 2480 });
    expect(pixels(of("a4", true), "d300")).toEqual({ width: 2480, height: 3508 });
    expect(pixels(of("a3"), "d150")).toEqual({ width: 2480, height: 1754 });
    expect(pixels(of("letter", true), "d200")).toEqual({ width: 1700, height: 2200 });
    // Paper can also be asked by the short side.
    expect(pixels(of("a4"), "s720")).toEqual({ width: 1018, height: 720 });
  });

  it("takes the shape of the view, and 16:9 while the view is unknown", () => {
    expect(pixels(of("screen", false, { width: 1000, height: 800 }), "s720")).toEqual({
      width: 900,
      height: 720,
    });
    expect(pixels(of("screen"), "s720")).toEqual({ width: 1280, height: 720 });
    expect(canTurn("screen")).toBe(false);
    expect(proportion(of("screen", true, { width: 4, height: 3 }))).toEqual({ width: 4, height: 3 });
  });

  it("keeps a typed size as it is", () => {
    expect(pixels(of("custom"), "s2160")).toEqual({ width: 1234, height: 567 });
  });

  it("follows the quality until the person picks a resolution the shape offers", () => {
    expect(resolutionOf(of("wide"), null, "draft")).toBe("s360");
    expect(resolutionOf(of("wide"), null, "best")).toBe("s1080");
    expect(resolutionOf(of("wide"), "s1440", "draft")).toBe("s1440");
    expect(resolutionOf(of("wide"), "d300", "good")).toBe("s720");
    expect(resolutionOf(of("a4"), "d300", "draft")).toBe("d300");
    expect(resolutionOf(of("a4"), null, "draft")).toBe("d72");
    expect(resolutionsFor("wide")).not.toContain("d150");
    expect(resolutionsFor("a3")).toContain("d150");
  });

  it("knows the memory limits of the renderer and the largest size of a shape that fits", () => {
    expect(fits({ width: 3840, height: 2160 }, 8 * GB)).toBe(true);
    expect(fits({ width: 4961, height: 3508 }, 8 * GB)).toBe(false);
    expect(fits({ width: 20_000, height: 16 }, 8 * GB)).toBe(false);
    const most = largestFit({ width: 4961, height: 3508 }, 8 * GB);
    expect(fits(most, 8 * GB)).toBe(true);
    expect(fits({ width: most.width + 2, height: most.height + 2 }, 8 * GB)).toBe(false);
    expect(most.width / most.height).toBeCloseTo(4961 / 3508, 2);
    expect(largestFit({ width: 640, height: 360 }, 8 * GB)).toEqual({ width: 640, height: 360 });
    // The longest side is limited too.
    expect(largestFit({ width: 32_768, height: 64 }, 8 * GB)).toEqual({ width: 16_384, height: 32 });
  });

  it("compares the picture with the view: as wide as it, so the height tells what comes in", () => {
    const view = { width: 1600, height: 900 };
    expect(heightOverView({ width: 1920, height: 1080 }, view)).toBeCloseTo(1);
    expect(heightOverView({ width: 1080, height: 1920 }, view)).toBeCloseTo(256 / 81);
    expect(tallerThanView({ width: 1080, height: 1920 }, view)).toBe(true);
    expect(tallerThanView({ width: 2520, height: 1080 }, view)).toBe(false);
    expect(tallerThanView({ width: 1920, height: 1080 }, view)).toBe(false);
  });
});
