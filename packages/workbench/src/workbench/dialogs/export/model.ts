import type { DxfVersion, ExportArea, ExportFormat, ExportOptions, ExportPoint } from "@bidcad/engine-client";
import { RATIO_SCALES } from "../new/model.ts";

/**
 * What the Export dialog is for: `export` (File > Export…, EXPORT: every format) or `plot` (Print…, PLOT
 * and Plot Preview: the sheet as PDF, PNG or SVG).
 */
export type ExportMode = "export" | "plot";

/** The dialog's tabs as menus and commands ask for them (`DialogRequest.tab`). */
export type ExportTab = "pdf" | "plot" | "preview" | undefined;

/** What the dialog edits. */
export interface ExportValues {
  format: ExportFormat;
  /** `Model` or a layout name. */
  layout: string;
  area: ExportArea;
  /** The picked window (model space, `window` area). */
  window: readonly [ExportPoint, ExportPoint] | null;
  /** A paper name, or `""` for the page setup's. */
  paper: string;
  orientation: "setup" | "portrait" | "landscape";
  /** `setup` (the page setup's), `fit`, or a ratio such as `1:50`. */
  scale: string;
  /** PNG resolution, dots per inch. */
  dpi: string;
  lineweights: "setup" | "on" | "off";
  /** A DXF version, or `drawing` for the drawing's own. */
  version: DxfVersion | "drawing";
  binary: boolean;
  /** The file name, extension included. */
  name: string;
}

export const MODEL = "Model";

/** The formats each mode offers, in the order shown. */
export function formatsFor(mode: ExportMode): readonly ExportFormat[] {
  return mode === "plot" ? ["pdf", "png", "svg"] : ["pdf", "png", "svg", "dxf"];
}

/** PNG resolutions offered (dots per inch of paper). */
export const DPI_CHOICES: readonly string[] = ["72", "150", "300", "600"];

/** The resolution of the plot preview (small and quick: a picture to look at, not a file). */
export const PREVIEW_DPI = 72;

/** Scales offered besides the page setup's and fitting to the paper. */
export const SCALE_CHOICES: readonly string[] = RATIO_SCALES;

/** The DXF versions offered, newest first. */
export const DXF_CHOICES: readonly DxfVersion[] = ["R2018", "R2013", "R2010", "R2007", "R2004", "R2000"];

export const isModel = (layout: string): boolean => layout.toLowerCase() === "model";

/** The file name `name` with the extension of `format`. */
export function withExtension(name: string, format: ExportFormat): string {
  const stem = name
    .trim()
    .replace(/\.(dxf|dwg|dwt|svg|pdf|png)$/i, "")
    .trim();
  return `${stem === "" ? "Drawing" : stem}.${format}`;
}

/** The mode a request opens the dialog in. */
export function modeOf(tab: ExportTab): ExportMode {
  return tab === "plot" || tab === "preview" ? "plot" : "export";
}

/** The dialog's opening values: the space shown, PDF, everything else as the page setup says. */
export function initialValues(layout: string | null, title: string): ExportValues {
  const shown = layout ?? MODEL;
  const model = isModel(shown);
  return {
    format: "pdf",
    layout: model ? MODEL : shown,
    area: model ? "extents" : "layout",
    window: null,
    paper: "",
    orientation: "setup",
    scale: model ? "fit" : "setup",
    dpi: "300",
    lineweights: "setup",
    version: "drawing",
    binary: false,
    name: withExtension(title, "pdf"),
  };
}

/** The values after choosing another format: the file name follows. */
export function withFormat(values: ExportValues, format: ExportFormat): ExportValues {
  return { ...values, format, name: withExtension(values.name, format) };
}

/** The values after choosing another space: a layout exports its sheet at its page setup's scale. */
export function withLayout(values: ExportValues, layout: string): ExportValues {
  const model = isModel(layout);
  return {
    ...values,
    layout: model ? MODEL : layout,
    area: model ? (values.area === "layout" ? "extents" : values.area) : "layout",
    scale: model ? (values.scale === "setup" ? "fit" : values.scale) : values.scale,
  };
}

/** A file name the browser can save: not empty, no path separators or control characters. */
export function validName(name: string): boolean {
  const n = name.trim();
  // biome-ignore lint/suspicious/noControlCharactersInRegex: control characters are what it refuses.
  return n !== "" && n.length <= 200 && !/[\\/:*?"<>|\u0000-\u001f]/.test(n) && !/^\.+$/.test(n);
}

/** What is missing before the export can run (`null`: nothing). */
export function problem(values: ExportValues): "name" | "window" | null {
  if (!validName(values.name)) return "name";
  if (
    values.format !== "dxf" &&
    isModel(values.layout) &&
    values.area === "window" &&
    values.window === null
  ) {
    return "window";
  }
  return null;
}

/** The export the values ask for (`exportDrawing`'s options). */
export function optionsFrom(values: ExportValues): ExportOptions {
  const name = withExtension(values.name, values.format);
  if (values.format === "dxf") {
    return {
      format: "dxf",
      name,
      ...(values.version === "drawing" ? {} : { version: values.version }),
      ...(values.binary ? { binary: true } : {}),
    };
  }
  const model = isModel(values.layout);
  const options: ExportOptions = { format: values.format, name, layout: model ? MODEL : values.layout };
  options.area = model ? values.area : "layout";
  if (model && values.area === "window" && values.window !== null) options.window = values.window;
  if (values.paper !== "") options.paper = values.paper;
  if (values.orientation !== "setup") options.landscape = values.orientation === "landscape";
  if (values.scale === "fit") options.scale = "fit";
  else if (values.scale !== "setup") options.scale = values.scale;
  if (values.lineweights !== "setup") options.lineweights = values.lineweights === "on";
  if (values.format === "png") options.dpi = Number(values.dpi);
  return options;
}

/** The options of a plot preview of `values`: the same sheet as a small PNG. */
export function previewOptions(values: ExportValues): ExportOptions {
  const base = optionsFrom({ ...values, format: "png" });
  return { ...base, format: "png", dpi: PREVIEW_DPI, name: "preview.png" };
}

/** A byte count as people read it (`12 KB`, `3.4 MB`). */
export function sizeText(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
