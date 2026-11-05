import type { ExportOptions, JsonValue, PrintOptions } from "@bidcad/engine-client";
import { type ExportValues, problem as exportProblem, isModel, optionsFrom } from "../export/model.ts";
import { type PlotArea, parseRatio, scaleFromRatio, type UnitContext } from "../pagesetup/model.ts";

/** A setting a plot can take from the page setup or override. */
export type Tri = "setup" | "on" | "off";

/** The Plot dialog's values: an export of a sheet, plus what a plot of a sheet can choose. */
export interface PlotValues extends ExportValues {
  /** Layouts only: after plotting, paper, orientation and lineweights are stored in the layout's page setup. */
  applyToLayout: boolean;
  /** Layouts only: the plot area (`setup`: the page setup's own); another one is for this plot only. */
  layoutArea: "setup" | PlotArea;
  upsideDown: Tri;
  transparency: Tri;
  /** A plot style table's name, `None`, or `""` for the page setup's. */
  plotStyleTable: string;
  /** Model space: centre the plot on the paper (the default). */
  center: boolean;
  /** Model space, when not centred: the plot's offset from the printable area's corner, mm. */
  offsetX: string;
  offsetY: string;
  /** A plotter's name, or `""` for none (a layout plots on its page setup's plotter). PDF only. */
  device: string;
}

/** The resolution of the full-size preview sheet (dots per inch of paper). */
export const SHEET_DPI = 150;

/** Values for the Plot dialog from the export dialog's starting values. */
export function withApply(values: ExportValues, applyToLayout = false): PlotValues {
  return {
    ...values,
    applyToLayout,
    layoutArea: "setup",
    upsideDown: "setup",
    transparency: "setup",
    plotStyleTable: "",
    center: true,
    offsetX: "0",
    offsetY: "0",
    device: "",
  };
}

/** The scale as the engine takes it: a ratio becomes paper units per drawing unit in the drawing's units. */
function engineScale(scale: string, units: UnitContext): number | string | undefined {
  if (scale === "fit" || scale === "setup") return scale === "fit" ? "fit" : undefined;
  const k = scaleFromRatio(scale, units);
  return k ?? undefined;
}

const triValue = (t: Tri): boolean | undefined => (t === "setup" ? undefined : t === "on");

/** An offset in millimetres typed by a person (`-1000` to `1000`), or `null`. */
export function parseOffset(text: string): number | null {
  const t = text.trim().replace(",", ".");
  if (t === "") return null;
  const n = Number(t);
  return Number.isFinite(n) && Math.abs(n) <= 1000 ? n : null;
}

/**
 * The export the values ask for. A layout plots its page setup's area, or the area chosen here for this
 * plot only (its page setup is not changed), at its page setup's scale; the scale, centring and offset only
 * count in model space, where a ratio is read in the drawing's units (the same reading the Page Setup
 * dialog uses).
 */
export function plotOptions(values: PlotValues, units: UnitContext): ExportOptions {
  const options = optionsFrom(values);
  delete options.scale;
  if (values.format === "dxf") return options;
  const model = isModel(values.layout);
  if (!model) {
    delete options.area;
    delete options.window;
    if (values.layoutArea !== "setup") {
      if (values.layoutArea !== "window") options.area = values.layoutArea;
      else if (values.window !== null) {
        options.area = "window";
        options.window = values.window;
      }
    }
  }
  if (model) {
    const scale = engineScale(values.scale, units);
    if (scale !== undefined) options.scale = scale;
    if (!values.center) {
      options.center = false;
      const x = parseOffset(values.offsetX);
      const y = parseOffset(values.offsetY);
      if (x !== null && y !== null) options.offset = [x, y];
    }
  }
  if (values.plotStyleTable !== "") options.plotStyleTable = values.plotStyleTable;
  const upsideDown = triValue(values.upsideDown);
  if (upsideDown !== undefined) options.upsideDown = upsideDown;
  const transparency = triValue(values.transparency);
  if (transparency !== undefined) options.plotTransparency = transparency;
  if (values.format === "pdf" && values.device !== "") options.device = values.device;
  return options;
}

/** The options of a print: the plot's, as a print-ready PDF (`printDrawing` sets the format). */
export function printOptions(values: PlotValues, units: UnitContext): PrintOptions {
  const {
    format: _format,
    dpi: _dpi,
    version: _version,
    binary: _binary,
    print: _print,
    ...rest
  } = plotOptions({ ...values, format: "pdf" }, units);
  return rest;
}

/** The options of a picture of the sheet (a thumbnail or the full-size preview). */
export function pictureOptions(values: PlotValues, units: UnitContext, dpi: number): ExportOptions {
  const base = plotOptions({ ...values, format: "png", dpi: String(dpi) }, units);
  return { ...base, format: "png", dpi, name: "preview.png" };
}

/** The key that tells whether a picture of the sheet must be made again. */
export function pictureKey(values: PlotValues, units: UnitContext): string {
  const { name: _name, ...rest } = pictureOptions(values, units, 72);
  return JSON.stringify(rest);
}

/**
 * The settings a layout keeps (`pagesetup` parameters): with "Apply to layout" the sheet's paper,
 * orientation, lineweights, plot style table, transparency and upside-down. `{}` when nothing differs from
 * the setup. The plot area is never kept: a plot passes it for itself (`plotOptions`).
 */
export function layoutParams(values: PlotValues): Record<string, JsonValue> {
  if (isModel(values.layout)) return {};
  const p: Record<string, JsonValue> = { layout: values.layout };
  let changed = false;
  if (values.applyToLayout) {
    if (values.paper !== "") {
      p.paper = values.paper;
      changed = true;
    }
    if (values.orientation !== "setup") {
      p.landscape = values.orientation === "landscape";
      changed = true;
    }
    if (values.lineweights !== "setup") {
      p.lineweights = values.lineweights === "on";
      changed = true;
    }
    if (values.plotStyleTable !== "") {
      p.plotStyleTable = values.plotStyleTable;
      changed = true;
    }
    const upsideDown = triValue(values.upsideDown);
    if (upsideDown !== undefined) {
      p.upsideDown = upsideDown;
      changed = true;
    }
    const transparency = triValue(values.transparency);
    if (transparency !== undefined) {
      p.plotTransparency = transparency;
      changed = true;
    }
  }
  return changed ? p : {};
}

/** A scale a person typed that the engine can use (`1:100`, `2:1`, a number). */
export function validScale(scale: string): boolean {
  return scale === "fit" || scale === "setup" || parseRatio(scale) !== null;
}

/** What is missing before the plot can run (`null`: nothing). */
export type PlotProblem = "name" | "window" | "scale" | "offset" | null;

export function plotProblem(values: PlotValues): PlotProblem {
  const base = exportProblem(values);
  if (base !== null) return base;
  const model = isModel(values.layout);
  if (!model && values.layoutArea === "window" && values.window === null) return "window";
  if (model && !validScale(values.scale)) return "scale";
  if (
    model &&
    !values.center &&
    (parseOffset(values.offsetX) === null || parseOffset(values.offsetY) === null)
  )
    return "offset";
  return null;
}
