import { describe, expect, it } from "vitest";
import { initialValues } from "../export/model.ts";
import type { UnitContext } from "../pagesetup/model.ts";
import { layoutParams, pictureKey, pictureOptions, plotOptions, validScale, withApply } from "./model.ts";

const MM: UnitContext = { insunits: 4, measurement: 1, paperMm: false };
const METRES: UnitContext = { insunits: 6, measurement: 1, paperMm: false };

const model = () => withApply(initialValues(null, "Site plan.dxf"));
const sheet = () => withApply(initialValues("Sheet A1", "Site plan.dxf"));

describe("plot options", () => {
  it("model space fits the extents by default", () => {
    expect(plotOptions(model(), MM)).toEqual({
      format: "pdf",
      name: "Site plan.pdf",
      layout: "Model",
      area: "extents",
      scale: "fit",
    });
  });

  it("reads a ratio in the drawing's units: 1:100 of a drawing in metres is 10 paper millimetres per unit", () => {
    expect(plotOptions({ ...model(), scale: "1:100" }, METRES).scale).toBeCloseTo(10);
    expect(plotOptions({ ...model(), scale: "1:100" }, MM).scale).toBeCloseTo(0.01);
  });

  it("a layout plots its whole sheet at the page setup's size: no scale is sent", () => {
    expect(plotOptions({ ...sheet(), scale: "1:50" }, MM)).toEqual({
      format: "pdf",
      name: "Site plan.pdf",
      layout: "Sheet A1",
      area: "layout",
    });
  });

  it("paper, orientation and lineweights override the page setup for this plot only", () => {
    const o = plotOptions({ ...sheet(), paper: "A3", orientation: "landscape", lineweights: "off" }, MM);
    expect(o).toMatchObject({ paper: "A3", landscape: true, lineweights: false });
  });

  it("the picture is a PNG at the dpi asked for, and the key ignores the file name", () => {
    expect(pictureOptions(model(), MM, 72)).toMatchObject({ format: "png", dpi: 72, name: "preview.png" });
    expect(pictureKey({ ...model(), name: "a.pdf" }, MM)).toBe(pictureKey({ ...model(), name: "b.pdf" }, MM));
    expect(pictureKey({ ...model(), scale: "1:50" }, MM)).not.toBe(pictureKey(model(), MM));
  });
});

describe("apply to layout", () => {
  it("keeps nothing unless it is asked for", () => {
    expect(layoutParams({ ...sheet(), paper: "A3" })).toEqual({});
    expect(layoutParams({ ...model(), applyToLayout: true, paper: "A3" })).toEqual({});
  });

  it("stores the paper, orientation and lineweights that were changed", () => {
    expect(
      layoutParams({
        ...sheet(),
        applyToLayout: true,
        paper: "A3",
        orientation: "portrait",
        lineweights: "on",
      }),
    ).toEqual({ layout: "Sheet A1", paper: "A3", landscape: false, lineweights: true });
    expect(layoutParams({ ...sheet(), applyToLayout: true })).toEqual({});
  });
});

describe("scales", () => {
  it("accepts fit, the page setup's and ratios", () => {
    expect(validScale("fit")).toBe(true);
    expect(validScale("setup")).toBe(true);
    expect(validScale("1:75")).toBe(true);
    expect(validScale("big")).toBe(false);
  });
});
