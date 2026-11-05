import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, num, str } from "../common/json.ts";

/** A layout's page setup as `pagesetup` reports it (paper sizes in millimetres). */
export interface Page {
  device: string;
  paper: string;
  /** The paper's short side and long side, as the engine keeps them (before orientation). */
  widthMm: number;
  heightMm: number;
  /** Left, bottom, right, top. */
  marginsMm: readonly [number, number, number, number];
  landscape: boolean;
  plotArea: string;
  scaleToFit: boolean;
  /** Paper units per drawing unit. */
  scale: number;
  plotStyleTable: string;
  center: boolean;
  lineweights: boolean;
  showPlotStyles: boolean;
  plotTransparency: boolean;
  /** The layout's paper units are millimetres whatever the drawing's measurement says. */
  paperMm: boolean;
  /** The plot is turned 180 degrees on the paper. */
  upsideDown: boolean;
  /** The window of the `window` plot area: `[x1, y1, x2, y2]` in the space's units. */
  window: PlotWindow | null;
  /** The named page setup this one was last applied from (`""` when it was edited directly). */
  name: string;
}

/** A plot window: left, bottom, right, top. */
export type PlotWindow = readonly [number, number, number, number];

/** What a plot covers (`layout` is a layout's whole sheet, not offered for model space). */
export type PlotArea = "layout" | "extents" | "display" | "limits" | "window";
export const PLOT_AREAS: readonly PlotArea[] = ["layout", "extents", "display", "limits", "window"];
/** The areas model space can plot. */
export const MODEL_PLOT_AREAS: readonly PlotArea[] = ["extents", "display", "limits", "window"];

/** The name `pagesetup` takes for model space's own page setup. */
export const MODEL_SPACE = "Model";

export const isModelSpace = (name: string): boolean => name.toLowerCase() === "model";

export function plotAreaOf(value: string, model: boolean): PlotArea {
  const area = PLOT_AREAS.find((a) => a === value) ?? (model ? "extents" : "layout");
  return model && area === "layout" ? "extents" : area;
}

export const NO_DEVICE = "None";
export const NO_STYLE_TABLE = "None";
export const CUSTOM_PAPER = "custom";

export function parsePage(value: JsonValue | undefined): Page {
  const o = asObject(value);
  const m = asArray(o.marginsMm).map((v) => num(v, 0));
  return {
    device: str(o.device, NO_DEVICE) || NO_DEVICE,
    paper: str(o.paper),
    widthMm: num(o.widthMm, 215.9),
    heightMm: num(o.heightMm, 279.4),
    marginsMm: [m[0] ?? 0, m[1] ?? 0, m[2] ?? 0, m[3] ?? 0],
    landscape: bool(o.landscape, true),
    plotArea: str(o.plotArea, "layout"),
    scaleToFit: bool(o.scaleToFit),
    scale: num(o.scale, 1) > 0 ? num(o.scale, 1) : 1,
    plotStyleTable: str(o.plotStyleTable),
    center: bool(o.center),
    lineweights: bool(o.lineweights, true),
    showPlotStyles: bool(o.showPlotStyles),
    plotTransparency: bool(o.plotTransparency),
    paperMm: bool(o.paperMm),
    upsideDown: bool(o.upsideDown),
    window: parseWindow(o.window),
    name: str(o.name),
  };
}

function parseWindow(value: JsonValue | undefined): PlotWindow | null {
  const [a, b, c, d] = asArray(value);
  return typeof a === "number" && typeof b === "number" && typeof c === "number" && typeof d === "number"
    ? [a, b, c, d]
    : null;
}

/** A layout and its page setup (`pagesetup` with `layout`). */
export interface LayoutPage {
  layout: string;
  page: Page;
}

export function parseLayoutPage(value: JsonValue | undefined, fallbackName: string): LayoutPage {
  const o = asObject(value);
  return { layout: str(o.layout, fallbackName), page: parsePage(o.page) };
}

/** A named page setup (saved in the drawing; `model` ones apply to model space only). */
export interface NamedSetup {
  name: string;
  model: boolean;
  page: Page;
}

/** Everything `pagesetup` `list` answers. */
export interface SetupList {
  /** The tab shown: a layout's name or `Model`. */
  current: string;
  layouts: LayoutPage[];
  model: Page;
  named: NamedSetup[];
  /** The plot style tables the drawing can use (its own, then the built-in ones). */
  tables: string[];
}

export function parseSetupList(value: JsonValue | undefined): SetupList {
  const o = asObject(value);
  return {
    current: str(o.current, MODEL_SPACE),
    layouts: asArray(o.layouts)
      .map((v) => {
        const l = asObject(v);
        return { layout: str(l.name), page: parsePage(l.page) };
      })
      .filter((l) => l.layout !== ""),
    model: parsePage(o.model),
    named: asArray(o.named)
      .map((v) => {
        const n = asObject(v);
        return { name: str(n.name), model: bool(n.model), page: parsePage(n.page) };
      })
      .filter((n) => n.name !== ""),
    tables: asArray(o.plotStyleTables)
      .map((v) => str(v))
      .filter((n) => n !== ""),
  };
}

// ---------- papers ----------

/** A standard paper: the name `pagesetup` takes, how it reads, and its size in millimetres. */
export interface StandardPaper {
  value: string;
  label: string;
  /** Short side and long side. */
  size: readonly [number, number];
}

export const STANDARD_PAPERS: readonly StandardPaper[] = [
  { value: "A4", label: "A4 (210 x 297 mm)", size: [210, 297] },
  { value: "A3", label: "A3 (297 x 420 mm)", size: [297, 420] },
  { value: "A2", label: "A2 (420 x 594 mm)", size: [420, 594] },
  { value: "A1", label: "A1 (594 x 841 mm)", size: [594, 841] },
  { value: "A0", label: "A0 (841 x 1189 mm)", size: [841, 1189] },
  { value: "Letter", label: 'Letter (8.5 x 11")', size: [215.9, 279.4] },
  { value: "Legal", label: 'Legal (8.5 x 14")', size: [215.9, 355.6] },
  { value: "ANSI B", label: 'ANSI B (11 x 17")', size: [279.4, 431.8] },
  { value: "ANSI C", label: 'ANSI C (17 x 22")', size: [431.8, 558.8] },
  { value: "ANSI D", label: 'ANSI D (22 x 34")', size: [558.8, 863.6] },
];

/** The standard paper of this size (either orientation), if there is one. */
export function standardPaperOf(widthMm: number, heightMm: number): StandardPaper | undefined {
  const [a, b] = widthMm <= heightMm ? [widthMm, heightMm] : [heightMm, widthMm];
  return STANDARD_PAPERS.find((p) => Math.abs(p.size[0] - a) < 0.6 && Math.abs(p.size[1] - b) < 0.6);
}

/** A paper of a plotter (`plottermanager get`). */
export interface DevicePaper {
  name: string;
  width: number;
  height: number;
}

/** A plotter as `plottermanager` lists it. */
export interface Device {
  name: string;
  output: "pdf" | "png" | "svg";
  description: string;
}

export function parseDevices(value: JsonValue | undefined): Device[] {
  return asArray(asObject(value).devices)
    .map((v) => {
      const o = asObject(v);
      const output: Device["output"] = o.output === "png" ? "png" : o.output === "svg" ? "svg" : "pdf";
      return { name: str(o.name), output, description: str(o.description) };
    })
    .filter((d) => d.name !== "");
}

export function parseDevicePapers(value: JsonValue | undefined): DevicePaper[] {
  return asArray(asObject(value).papers)
    .map((v) => {
      const o = asObject(v);
      return { name: str(o.name), width: num(o.width, 0), height: num(o.height, 0) };
    })
    .filter((p) => p.name !== "" && p.width > 0 && p.height > 0);
}

// ---------- scale ----------

/** The scales offered (paper : drawing). */
export const SCALE_PRESETS: readonly string[] = [
  "1:1",
  "1:2",
  "1:5",
  "1:10",
  "1:20",
  "1:25",
  "1:50",
  "1:100",
  "1:200",
  "1:500",
  "1:1000",
  "2:1",
  "5:1",
  "10:1",
];

/** Millimetres in one drawing unit for each INSUNITS code the engine knows (`0` is unitless). */
const INSUNITS_MM: readonly number[] = [
  0, 25.4, 304.8, 1_609_344, 1, 10, 1000, 1_000_000, 0.0000254, 0.0254, 914.4, 0.0000001, 0.000001, 0.001,
  100, 10_000, 100_000, 1e12, 1.495978707e14, 9.4607304725808e18, 3.0856775814914e19, 304.8006096, 25.4000508,
  914.4018288, 1_609_347.2189,
];

/** What the drawing's units are, for turning a scale ratio into the engine's paper units per drawing unit. */
export interface UnitContext {
  /** INSUNITS: 0 is unitless, 1 inches, 4 millimetres, 6 metres, … */
  insunits: number;
  /** MEASUREMENT: 0 English, 1 metric. */
  measurement: number;
  /** The layout's paper units are millimetres. */
  paperMm: boolean;
}

export const DEFAULT_UNITS: UnitContext = { insunits: 0, measurement: 1, paperMm: false };

/** Millimetres in one paper unit of the layout. */
export function paperUnitMm(u: UnitContext): number {
  return u.paperMm || u.measurement === 1 ? 1 : 25.4;
}

/** Millimetres in one drawing unit (a unitless drawing counts in paper units). */
export function drawingUnitMm(u: UnitContext): number {
  const mm = INSUNITS_MM[u.insunits];
  return mm === undefined || mm === 0 ? paperUnitMm(u) : mm;
}

/** A ratio typed by a person: `1:100`, `2:1`, `1 : 12.5`, `1/50`, or a plain number (paper : 1 drawing). */
export function parseRatio(text: string): number | null {
  const t = text.trim();
  const m = /^(\d+(?:[.,]\d+)?)\s*[:/=]\s*(\d+(?:[.,]\d+)?)$/.exec(t);
  const num = (s: string | undefined) => Number((s ?? "").replace(",", "."));
  if (m !== null) {
    const a = num(m[1]);
    const b = num(m[2]);
    return a > 0 && b > 0 && Number.isFinite(a / b) ? a / b : null;
  }
  if (/^\d+(?:[.,]\d+)?$/.test(t)) {
    const v = num(t);
    return v > 0 ? v : null;
  }
  return null;
}

/** The engine's scale (paper units per drawing unit) for a ratio, in the drawing's units; `null` for a bad ratio. */
export function scaleFromRatio(text: string, u: UnitContext): number | null {
  const r = parseRatio(text);
  if (r === null) return null;
  const k = (r * drawingUnitMm(u)) / paperUnitMm(u);
  return Number.isFinite(k) && k > 0 ? k : null;
}

const trim = (n: number) => String(Number(n.toPrecision(6)));

/** The ratio (paper : drawing) an engine scale stands for, as people write it (`1:100`, `2:1`). */
export function ratioFromScale(k: number, u: UnitContext): string {
  const r = (k * paperUnitMm(u)) / drawingUnitMm(u);
  if (!(r > 0) || !Number.isFinite(r)) return "1:1";
  return r >= 1 ? `${trim(r)}:1` : `1:${trim(1 / r)}`;
}

// ---------- the form ----------

/** What the Page Setup dialog edits for one layout. */
export interface PageValues {
  device: string;
  /** A standard paper's name, a plotter paper's name, or `custom`. */
  paper: string;
  customWidth: string;
  customHeight: string;
  landscape: boolean;
  margins: readonly [string, string, string, string];
  center: boolean;
  fit: boolean;
  /** A ratio such as `1:100` (a preset or typed). */
  ratio: string;
  plotStyleTable: string;
  showPlotStyles: boolean;
  lineweights: boolean;
  plotTransparency: boolean;
  plotArea: PlotArea;
  window: PlotWindow | null;
  upsideDown: boolean;
}

const mm = (n: number) => String(Math.round(n * 100) / 100);

/** The form's values for a page, with the plotter's papers when it has them. */
export function valuesFromPage(
  page: Page,
  units: UnitContext,
  devicePapers: readonly DevicePaper[],
  model = false,
): PageValues {
  const onDevice = devicePapers.find((p) => p.name.toLowerCase() === page.paper.toLowerCase());
  const std = standardPaperOf(page.widthMm, page.heightMm);
  const paper = onDevice !== undefined ? onDevice.name : std !== undefined ? std.value : CUSTOM_PAPER;
  return {
    device: page.device,
    paper,
    customWidth: mm(Math.min(page.widthMm, page.heightMm)),
    customHeight: mm(Math.max(page.widthMm, page.heightMm)),
    landscape: page.landscape,
    margins: [mm(page.marginsMm[0]), mm(page.marginsMm[1]), mm(page.marginsMm[2]), mm(page.marginsMm[3])],
    center: page.center,
    fit: page.scaleToFit,
    ratio: ratioFromScale(page.scale, units),
    plotStyleTable: page.plotStyleTable.trim() === "" ? NO_STYLE_TABLE : page.plotStyleTable,
    showPlotStyles: page.showPlotStyles,
    lineweights: page.lineweights,
    plotTransparency: page.plotTransparency,
    plotArea: plotAreaOf(page.plotArea, model),
    window: page.window,
    upsideDown: page.upsideDown,
  };
}

/** A size in millimetres typed by a person (`> 0`, at most 5080), or `null`. */
export function parseMm(text: string, max = 5080): number | null {
  const t = text.trim().replace(",", ".");
  if (t === "") return null;
  const n = Number(t);
  return Number.isFinite(n) && n > 0 && n <= max ? n : null;
}

/** A margin in millimetres (`0` to `1000`), or `null`. */
export function parseMargin(text: string): number | null {
  const t = text.trim().replace(",", ".");
  if (t === "") return null;
  const n = Number(t);
  return Number.isFinite(n) && n >= 0 && n <= 1000 ? n : null;
}

/** What is wrong with the values, if anything. */
export type PageProblem = "size" | "margins" | "scale" | "window" | null;

export function pageProblem(values: PageValues, units: UnitContext): PageProblem {
  if (
    values.paper === CUSTOM_PAPER &&
    (parseMm(values.customWidth) === null || parseMm(values.customHeight) === null)
  ) {
    return "size";
  }
  if (values.margins.some((m) => parseMargin(m) === null)) return "margins";
  if (values.plotArea === "window" && values.window === null) return "window";
  if (!values.fit && scaleFromRatio(values.ratio, units) === null) return "scale";
  return null;
}

const sameNumber = (a: number, b: number) => Math.abs(a - b) < 1e-9 * Math.max(1, Math.abs(a), Math.abs(b));

/**
 * The `pagesetup` parameters that turn `before` into `values` (only what changed; `{}` when nothing did).
 * A changed plotter always carries the orientation, so the plotter's own default does not replace the one
 * the person sees.
 */
export function changesFor(
  before: PageValues,
  values: PageValues,
  units: UnitContext,
): Record<string, JsonValue> {
  const p: Record<string, JsonValue> = {};
  if (values.device !== before.device) p.device = values.device;
  if (values.paper === CUSTOM_PAPER) {
    if (
      before.paper !== CUSTOM_PAPER ||
      values.customWidth !== before.customWidth ||
      values.customHeight !== before.customHeight
    ) {
      const w = parseMm(values.customWidth);
      const h = parseMm(values.customHeight);
      if (w !== null && h !== null) {
        p.width = w;
        p.height = h;
      }
    }
  } else if (values.paper !== before.paper || values.device !== before.device) {
    p.paper = values.paper;
  }
  if (values.landscape !== before.landscape || values.device !== before.device)
    p.landscape = values.landscape;
  const margins = values.margins.map((m) => parseMargin(m));
  if (
    values.margins.some((m, i) => m !== before.margins[i]) &&
    margins.every((m): m is number => m !== null)
  ) {
    p.margins = margins;
  }
  if (values.center !== before.center) p.center = values.center;
  if (values.fit !== before.fit) p.scaleToFit = values.fit;
  if (!values.fit) {
    const k = scaleFromRatio(values.ratio, units);
    const was = scaleFromRatio(before.ratio, units);
    if (k !== null && (was === null || !sameNumber(k, was) || before.fit)) p.scale = k;
  }
  if (values.plotStyleTable !== before.plotStyleTable) p.plotStyleTable = values.plotStyleTable;
  if (values.showPlotStyles !== before.showPlotStyles) p.displayPlotStyles = values.showPlotStyles;
  if (values.lineweights !== before.lineweights) p.lineweights = values.lineweights;
  if (values.plotTransparency !== before.plotTransparency) p.plotTransparency = values.plotTransparency;
  if (values.upsideDown !== before.upsideDown) p.upsideDown = values.upsideDown;
  if (values.window !== null && !sameWindow(values.window, before.window))
    p.window = windowParam(values.window);
  if (values.plotArea !== before.plotArea) p.plotArea = values.plotArea;
  return p;
}

function sameWindow(a: PlotWindow | null, b: PlotWindow | null): boolean {
  return a === b || (a !== null && b !== null && a.every((v, i) => v === b[i]));
}

/** `pagesetup`'s `window` parameter: two corners. */
export function windowParam(w: PlotWindow): JsonValue {
  return [
    [w[0], w[1]],
    [w[2], w[3]],
  ];
}

/** The settings another layout's page setup passes on when it is imported (the sheet, not the plotter's files). */
export function importParams(page: Page): Record<string, JsonValue> {
  return {
    device: page.device,
    width: Math.min(page.widthMm, page.heightMm),
    height: Math.max(page.widthMm, page.heightMm),
    landscape: page.landscape,
    margins: [...page.marginsMm],
    center: page.center,
    scaleToFit: page.scaleToFit,
    scale: page.scale,
    plotStyleTable: page.plotStyleTable === "" ? NO_STYLE_TABLE : page.plotStyleTable,
    displayPlotStyles: page.showPlotStyles,
    lineweights: page.lineweights,
    plotTransparency: page.plotTransparency,
    upsideDown: page.upsideDown,
  };
}

/** The bytes of a file as base64 (what `pagesetup` import takes as `data`). */
export function base64Of(bytes: ArrayBuffer): string {
  const view = new Uint8Array(bytes);
  let text = "";
  for (let i = 0; i < view.length; i += 0x8000) {
    text += String.fromCharCode(...view.subarray(i, i + 0x8000));
  }
  return btoa(text);
}

/** A page setup name a person may give (the engine's own check: not empty, at most 255 characters, no `<>/\\":;?*|,=\``). */
export function validSetupName(name: string): boolean {
  const n = name.trim();
  // biome-ignore lint/suspicious/noControlCharactersInRegex: control characters are what it refuses.
  return n !== "" && n.length <= 255 && !/[<>/\\":;?*|,=`\u0000-\u001f\u007f]/.test(n);
}
