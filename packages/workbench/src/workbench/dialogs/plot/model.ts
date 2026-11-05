import type { ExportOptions, JsonValue } from "@bidcad/engine-client";
import { type ExportValues, isModel, optionsFrom } from "../export/model.ts";
import { parseRatio, scaleFromRatio, type UnitContext } from "../pagesetup/model.ts";

/** The Plot dialog's values: an export of a sheet, plus whether the sheet's settings are kept in the layout. */
export interface PlotValues extends ExportValues {
  /** Layouts only: after plotting, paper, orientation and lineweights are stored in the layout's page setup. */
  applyToLayout: boolean;
}

/** The resolution of the full-size preview sheet (dots per inch of paper). */
export const SHEET_DPI = 150;

export function withApply(values: ExportValues, applyToLayout = false): PlotValues {
  return { ...values, applyToLayout };
}

/** The scale as the engine takes it: a ratio becomes paper units per drawing unit in the drawing's units. */
function engineScale(scale: string, units: UnitContext): number | string | undefined {
  if (scale === "fit" || scale === "setup") return scale === "fit" ? "fit" : undefined;
  const k = scaleFromRatio(scale, units);
  return k ?? undefined;
}

/**
 * The export the values ask for. A layout always plots its whole sheet, so the scale only counts in model
 * space, where a ratio is read in the drawing's units (the same reading the Page Setup dialog uses).
 */
export function plotOptions(values: PlotValues, units: UnitContext): ExportOptions {
  const options = optionsFrom(values);
  delete options.scale;
  if (isModel(values.layout) && values.format !== "dxf") {
    const scale = engineScale(values.scale, units);
    if (scale !== undefined) options.scale = scale;
  }
  return options;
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

/** The settings a layout keeps when "Apply to layout" is on (`pagesetup` parameters); `{}` when nothing differs from the setup. */
export function layoutParams(values: PlotValues): Record<string, JsonValue> {
  if (isModel(values.layout) || !values.applyToLayout) return {};
  const p: Record<string, JsonValue> = { layout: values.layout };
  let changed = false;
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
  return changed ? p : {};
}

/** A scale a person typed that the engine can use (`1:100`, `2:1`, a number). */
export function validScale(scale: string): boolean {
  return scale === "fit" || scale === "setup" || parseRatio(scale) !== null;
}
