import { describe, expect, it } from "vitest";
import { initialValues } from "../export/model.ts";
import type { UnitContext } from "../pagesetup/model.ts";
import {
  layoutParams,
  parseOffset,
  pictureKey,
  pictureOptions,
  plotOptions,
  plotProblem,
  printOptions,
  validScale,
  withApply,
} from "./model.ts";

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

  it("a layout plots its page setup's area at the page setup's size: no area and no scale are sent", () => {
    expect(plotOptions({ ...sheet(), scale: "1:50" }, MM)).toEqual({
      format: "pdf",
      name: "Site plan.pdf",
      layout: "Sheet A1",
    });
  });

  it("a layout's plot area chosen here is passed for this plot only", () => {
    expect(plotOptions({ ...sheet(), layoutArea: "layout" }, MM).area).toBe("layout");
    expect(plotOptions({ ...sheet(), layoutArea: "extents" }, MM)).toMatchObject({ area: "extents" });
    expect(plotOptions({ ...sheet(), layoutArea: "display" }, MM)).toMatchObject({ area: "display" });
    const corners = [
      [1, 2],
      [3, 4],
    ] as const;
    expect(plotOptions({ ...sheet(), layoutArea: "window", window: corners }, MM)).toMatchObject({
      area: "window",
      window: corners,
    });
    // A window not picked yet sends no area (the dialog asks for the corners first).
    expect(plotOptions({ ...sheet(), layoutArea: "window" }, MM)).not.toHaveProperty("area");
    // Model space's own area and window never leak into a layout's plot.
    expect(plotOptions({ ...sheet(), area: "window", window: corners }, MM)).not.toHaveProperty("window");
    expect(printOptions({ ...sheet(), layoutArea: "limits" }, MM)).toMatchObject({ area: "limits" });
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

describe("what a plot of a sheet can choose", () => {
  it("sends the plot style table, upside-down and transparency only when they are chosen", () => {
    const plain = plotOptions(model(), MM);
    expect(plain).not.toHaveProperty("plotStyleTable");
    expect(plain).not.toHaveProperty("upsideDown");
    expect(plain).not.toHaveProperty("plotTransparency");
    expect(
      plotOptions(
        { ...model(), plotStyleTable: "monochrome.ctb", upsideDown: "on", transparency: "off" },
        MM,
      ),
    ).toMatchObject({ plotStyleTable: "monochrome.ctb", upsideDown: true, plotTransparency: false });
    // "None" is a choice: no table, whatever the page setup says.
    expect(plotOptions({ ...model(), plotStyleTable: "None" }, MM).plotStyleTable).toBe("None");
  });

  it("centring and an offset count in model space; a layout sends neither", () => {
    expect(plotOptions({ ...model(), center: false, offsetX: "10", offsetY: "-5" }, MM)).toMatchObject({
      center: false,
      offset: [10, -5],
    });
    expect(plotOptions({ ...model(), center: true, offsetX: "10" }, MM)).not.toHaveProperty("offset");
    expect(plotOptions({ ...sheet(), center: false, offsetX: "10" }, MM)).not.toHaveProperty("center");
  });

  it("a plotter is sent for a PDF only", () => {
    expect(plotOptions({ ...model(), device: "BidCad PDF" }, MM).device).toBe("BidCad PDF");
    expect(plotOptions({ ...model(), format: "svg", device: "BidCad PDF" }, MM)).not.toHaveProperty("device");
    expect(pictureOptions({ ...model(), device: "BidCad PDF" }, MM, 72)).not.toHaveProperty("device");
  });

  it("a print is the plot as a PDF without the file format's own settings", () => {
    const p = printOptions({ ...model(), format: "png", dpi: "600", upsideDown: "on" }, MM);
    expect(p).toMatchObject({ layout: "Model", area: "extents", upsideDown: true, name: "Site plan.pdf" });
    for (const key of ["format", "dpi", "version", "binary", "print"]) expect(p).not.toHaveProperty(key);
  });

  it("a layout never keeps its plot area; with Apply to layout it keeps the sheet's other choices", () => {
    expect(layoutParams({ ...sheet(), layoutArea: "extents" })).toEqual({});
    expect(
      layoutParams({
        ...sheet(),
        applyToLayout: true,
        layoutArea: "window",
        window: [
          [1, 2],
          [3, 4],
        ],
      }),
    ).toEqual({});
    expect(
      layoutParams({
        ...sheet(),
        applyToLayout: true,
        plotStyleTable: "None",
        upsideDown: "on",
        transparency: "on",
      }),
    ).toEqual({
      layout: "Sheet A1",
      plotStyleTable: "None",
      upsideDown: true,
      plotTransparency: true,
    });
    expect(layoutParams({ ...model(), layoutArea: "extents" })).toEqual({});
  });

  it("says what is missing: a window for a layout area or model space, a scale, an offset", () => {
    expect(plotProblem(model())).toBeNull();
    expect(plotProblem({ ...sheet(), layoutArea: "window" })).toBe("window");
    expect(plotProblem({ ...model(), area: "window" })).toBe("window");
    expect(plotProblem({ ...model(), scale: "big" })).toBe("scale");
    expect(plotProblem({ ...model(), center: false, offsetY: "far" })).toBe("offset");
    expect(plotProblem({ ...model(), center: true, offsetY: "far" })).toBeNull();
    expect(plotProblem({ ...model(), name: "a/b" })).toBe("name");
    expect(parseOffset("1,5")).toBe(1.5);
    expect(parseOffset("5000")).toBeNull();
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
