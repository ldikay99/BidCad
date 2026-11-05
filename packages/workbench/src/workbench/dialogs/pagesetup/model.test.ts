import { describe, expect, it } from "vitest";
import {
  base64Of,
  CUSTOM_PAPER,
  changesFor,
  DEFAULT_UNITS,
  importParams,
  pageProblem,
  parseMargin,
  parseMm,
  parsePage,
  parseRatio,
  parseSetupList,
  ratioFromScale,
  scaleFromRatio,
  standardPaperOf,
  type UnitContext,
  validSetupName,
  valuesFromPage,
} from "./model.ts";

const METRIC_MM: UnitContext = { insunits: 4, measurement: 1, paperMm: false };
const METRIC_M: UnitContext = { insunits: 6, measurement: 1, paperMm: false };
const INCHES: UnitContext = { insunits: 1, measurement: 0, paperMm: false };

const PAGE = parsePage({
  device: "None",
  paper: "ISO A3 (297.00 x 420.00 MM)",
  widthMm: 297,
  heightMm: 420,
  marginsMm: [5, 5, 5, 5],
  landscape: true,
  plotArea: "layout",
  scaleToFit: false,
  scale: 0.01,
  plotStyleTable: "",
  center: false,
  lineweights: true,
  showPlotStyles: false,
  plotTransparency: false,
  paperMm: true,
});

describe("scale ratios", () => {
  it("reads ratios, with a colon, a slash or a plain number", () => {
    expect(parseRatio("1:100")).toBeCloseTo(0.01);
    expect(parseRatio(" 2 : 1 ")).toBe(2);
    expect(parseRatio("1/50")).toBeCloseTo(0.02);
    expect(parseRatio("1,5:1")).toBe(1.5);
    expect(parseRatio("0.5")).toBe(0.5);
  });

  it("refuses what is not a positive ratio", () => {
    for (const bad of ["", "abc", "0:1", "1:0", "-1:2", "1:2:3", "1:", ":5"])
      expect(parseRatio(bad)).toBeNull();
  });

  it("is unit aware: 1:100 of a drawing in millimetres is 0.01, in metres 10, in inches 0.254 paper millimetres", () => {
    expect(scaleFromRatio("1:100", METRIC_MM)).toBeCloseTo(0.01);
    expect(scaleFromRatio("1:100", METRIC_M)).toBeCloseTo(10);
    // Inches on an inch-based sheet (paper units are inches): 1:1 stays 1.
    expect(scaleFromRatio("1:1", INCHES)).toBeCloseTo(1);
    // A unitless drawing counts in paper units.
    expect(scaleFromRatio("1:100", DEFAULT_UNITS)).toBeCloseTo(0.01);
  });

  it("goes back from the engine's scale to the ratio people read", () => {
    expect(ratioFromScale(0.01, METRIC_MM)).toBe("1:100");
    expect(ratioFromScale(10, METRIC_M)).toBe("1:100");
    expect(ratioFromScale(2, METRIC_MM)).toBe("2:1");
    expect(ratioFromScale(1 / 12.5, METRIC_MM)).toBe("1:12.5");
    expect(ratioFromScale(Number.NaN, METRIC_MM)).toBe("1:1");
  });
});

describe("papers", () => {
  it("finds a standard paper in either orientation", () => {
    expect(standardPaperOf(297, 420)?.value).toBe("A3");
    expect(standardPaperOf(420, 297)?.value).toBe("A3");
    expect(standardPaperOf(215.9, 279.4)?.value).toBe("Letter");
    expect(standardPaperOf(100, 100)).toBeUndefined();
  });

  it("parses millimetres and margins", () => {
    expect(parseMm("297")).toBe(297);
    expect(parseMm("12,5")).toBe(12.5);
    expect(parseMm("0")).toBeNull();
    expect(parseMm("6000")).toBeNull();
    expect(parseMargin("0")).toBe(0);
    expect(parseMargin("-1")).toBeNull();
    expect(parseMargin("1001")).toBeNull();
  });
});

describe("the form", () => {
  const units: UnitContext = { ...METRIC_MM, paperMm: true };
  const before = valuesFromPage(PAGE, units, []);

  it("shows the engine's page: A3 landscape, 1:100, no plot style table", () => {
    expect(before.paper).toBe("A3");
    expect(before.landscape).toBe(true);
    expect(before.ratio).toBe("1:100");
    expect(before.plotStyleTable).toBe("None");
    expect(before.margins).toEqual(["5", "5", "5", "5"]);
  });

  it("sends nothing when nothing changed", () => {
    expect(changesFor(before, before, units)).toEqual({});
  });

  it("sends only what changed, with the scale in the drawing's units", () => {
    const next = { ...before, paper: "A2", ratio: "1:50", plotStyleTable: "monochrome.ctb", center: true };
    expect(changesFor(before, next, units)).toEqual({
      paper: "A2",
      scale: 0.02,
      plotStyleTable: "monochrome.ctb",
      center: true,
    });
  });

  it("fit to paper sends scaleToFit and no scale; leaving it sends the scale again", () => {
    const fit = { ...before, fit: true };
    expect(changesFor(before, fit, units)).toEqual({ scaleToFit: true });
    expect(changesFor(fit, { ...fit, fit: false }, units)).toEqual({ scaleToFit: false, scale: 0.01 });
  });

  it("a custom size sends width and height", () => {
    const next = { ...before, paper: CUSTOM_PAPER, customWidth: "200", customHeight: "300" };
    expect(changesFor(before, next, units)).toEqual({ width: 200, height: 300 });
  });

  it("changing the plotter always carries the paper and orientation shown", () => {
    const next = { ...before, device: "BidCad PNG" };
    expect(changesFor(before, next, units)).toEqual({ device: "BidCad PNG", paper: "A3", landscape: true });
  });

  it("changed margins go as a list of four numbers", () => {
    const next = { ...before, margins: ["10", "5", "5", "5"] as const };
    expect(changesFor(before, next, units)).toEqual({ margins: [10, 5, 5, 5] });
  });

  it("says what is wrong: a custom size, a margin or a scale", () => {
    expect(pageProblem(before, units)).toBeNull();
    expect(pageProblem({ ...before, paper: CUSTOM_PAPER, customWidth: "x" }, units)).toBe("size");
    expect(pageProblem({ ...before, margins: ["", "5", "5", "5"] }, units)).toBe("margins");
    expect(pageProblem({ ...before, ratio: "abc" }, units)).toBe("scale");
    // A scale that is not used is not a problem.
    expect(pageProblem({ ...before, ratio: "abc", fit: true }, units)).toBeNull();
  });

  it("a page imported from another layout carries its sheet and plot settings", () => {
    expect(importParams(PAGE)).toMatchObject({
      device: "None",
      width: 297,
      height: 420,
      landscape: true,
      scale: 0.01,
      plotStyleTable: "None",
    });
  });
});

describe("plot area, window and upside-down", () => {
  const units = METRIC_MM;
  const before = valuesFromPage(PAGE, units, []);

  it("reads the stored area, window, upside-down and the named page setup it came from", () => {
    const page = parsePage({ plotArea: "window", window: [1, 2, 30, 40], upsideDown: true, name: "A3 plot" });
    expect(page).toMatchObject({
      plotArea: "window",
      window: [1, 2, 30, 40],
      upsideDown: true,
      name: "A3 plot",
    });
    expect(parsePage({ window: [1, 2] }).window).toBeNull();
    expect(valuesFromPage(PAGE, units, []).plotArea).toBe("layout");
    // Model space has no sheet: a stored `layout` area reads as the extents.
    expect(valuesFromPage(PAGE, units, [], true).plotArea).toBe("extents");
  });

  it("sends only what changed: upside-down, the window as two corners, then the area", () => {
    expect(changesFor(before, { ...before, upsideDown: true }, units)).toEqual({ upsideDown: true });
    expect(changesFor(before, { ...before, plotArea: "window", window: [10, 20, 30, 40] }, units)).toEqual({
      window: [
        [10, 20],
        [30, 40],
      ],
      plotArea: "window",
    });
    expect(changesFor(before, { ...before, plotArea: "limits" }, units)).toEqual({ plotArea: "limits" });
  });

  it("a window area without its window is a problem", () => {
    expect(pageProblem({ ...before, plotArea: "window", window: null }, units)).toBe("window");
    expect(pageProblem({ ...before, plotArea: "window", window: [0, 0, 5, 5] }, units)).toBeNull();
  });

  it("a page imported from another layout keeps its upside-down", () => {
    expect(importParams(parsePage({ upsideDown: true }))).toMatchObject({ upsideDown: true });
  });
});

describe("the named page setup list", () => {
  it("is read with the current tab, every layout, model space and the saved setups", () => {
    const list = parseSetupList({
      current: "Layout2",
      layouts: [
        { name: "Layout1", page: { paper: "A4" } },
        { name: "", page: {} },
      ],
      model: { plotArea: "extents" },
      named: [
        { name: "Check", model: false, page: { scale: 0.5 } },
        { name: "Model A4", model: true, page: {} },
        { page: {} },
      ],
      plotStyleTables: ["monochrome.ctb", 3],
    });
    expect(list.current).toBe("Layout2");
    expect(list.layouts.map((l) => l.layout)).toEqual(["Layout1"]);
    expect(list.model.plotArea).toBe("extents");
    expect(list.named.map((n) => [n.name, n.model])).toEqual([
      ["Check", false],
      ["Model A4", true],
    ]);
    expect(list.tables).toEqual(["monochrome.ctb"]);
    expect(parseSetupList(undefined).current).toBe("Model");
  });

  it("page setup names are checked as the engine checks them", () => {
    expect(validSetupName("  Plot A3 ")).toBe(true);
    for (const bad of ["", "   ", "a/b", "x\ny", "q?", 'a"b', "n".repeat(256)]) {
      expect(validSetupName(bad)).toBe(false);
    }
  });

  it("a file's bytes become base64, in blocks that do not overflow the call stack", () => {
    const bytes = new Uint8Array(100_000).fill(65);
    expect(base64Of(bytes.buffer).startsWith("QUFB")).toBe(true);
    expect(atob(base64Of(bytes.buffer)).length).toBe(100_000);
  });
});

describe("parsePage", () => {
  it("falls back to usable values for a hostile answer", () => {
    const page = parsePage({ scale: -3, marginsMm: "x", widthMm: "wide" });
    expect(page.scale).toBe(1);
    expect(page.marginsMm).toEqual([0, 0, 0, 0]);
    expect(page.device).toBe("None");
  });
});
