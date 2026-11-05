// Exporting drawings in the browser: DXF (any version BidCad writes), SVG, PDF and PNG made in a
// worker of their own (the export worker), so a large export never blocks the editing engine.
//
// How one export runs:
//  1. the editing engine writes the drawings as DXF (`doc.snapshot`): the only step on the editing
//     worker; the active drawing's part of that buffer is used;
//  2. the buffer is moved (transferred, never copied) to the export worker: a second instance of the
//     same engine module, started on the first export (the same worker script and wasm, so nothing more
//     is downloaded) and closed again after a quiet while;
//  3. the export worker reads the snapshot and makes the file with the engine's own commands
//     (`exportpdf`, `plot` with `output: png | svg`; DXF is written at the version asked for), reporting
//     its progress; the file comes back as a transferred buffer and is handed out as a `Blob`.
// Cancelling terminates the export worker (the work stops at once); the next export starts a new one.
//
// The parameters are the commands' own JSON (see `exportCommand`): an AI or a script that runs
// `cmd.execute("plot", …)` in the engine gets the same file the Export dialog downloads.
import type { DxfVersion, ErrorInfo, Snapshot, View } from "@bidcad/protocol";

// Types only: the helpers and the exporter are in `exporter.ts` (loaded on the first export), the
// error in `errors.ts`.

/** The file formats `exportDrawing` makes. */
export type ExportFormat = "dxf" | "svg" | "pdf" | "png";

/**
 * What part of the space an export shows: `extents` (everything), `display` (the view on screen),
 * `limits` (the drawing limits) or `window` (`window`'s corners); a layout also has `layout` (its whole
 * sheet). In the export worker a layout's `display` is the view the drawing saved for it, else its whole
 * sheet (the worker has no view of the sheet being edited).
 */
export type ExportArea = "extents" | "display" | "limits" | "window" | "layout";

export type ExportPoint = readonly [number, number];

export interface ExportOptions {
  format: ExportFormat;
  /** `Model` or a layout's name. Default: the space shown in the active drawing. */
  layout?: string;
  /**
   * Default: `extents` in model space; a layout plots its page setup's own area. An area given to a layout
   * is for this export only: its page setup is not changed.
   */
  area?: ExportArea;
  /** The corners of the `window` area (drawing units; a layout's in sheet units). */
  window?: readonly [ExportPoint, ExportPoint];
  /** A paper name (`A4`, `A3`, `Letter`, `ANSI B`, …). Default: the layout's page setup. */
  paper?: string;
  landscape?: boolean;
  /**
   * `fit` scales the area to the paper; a number is paper units per drawing unit; `"1:50"` is paper : model.
   * Default: fit in model space, the page setup's scale in a layout.
   */
  scale?: "fit" | number | string;
  /** PNG resolution in dots per inch of paper (50–2400; default 300). */
  dpi?: number;
  /** Draw object lineweights (default: the page setup's, always in model space). */
  lineweights?: boolean;
  /** Plot style table (`monochrome.ctb`, a drawing's own table, or `None`). Default: the page setup's. */
  plotStyleTable?: string;
  /** Model space: centre the plot on the paper (default true). */
  center?: boolean;
  /** Model space, when not centred: the plot's offset from the printable area's corner, mm. */
  offset?: readonly [number, number];
  /** Plot transparency (default: the page setup's). */
  plotTransparency?: boolean;
  /** Plot upside-down: turned 180° on the paper (default: the page setup's). */
  upsideDown?: boolean;
  /**
   * A plotter configuration (`plottermanager`): its paper sizes and margins, and for `plot` its output.
   * The export worker knows the built-in plotters; `None` plots without one.
   */
  device?: string;
  /**
   * PDF only: a print-ready file (printed at 100 % on paper of its own size); the result carries the
   * paper. `printDrawing` sets it.
   */
  print?: boolean;
  /** DXF version (default: the drawing's own). */
  version?: DxfVersion;
  /** Binary DXF. */
  binary?: boolean;
  /** The file name (default: the drawing's title with the format's extension). */
  name?: string;
}

export type ExportPhase = "snapshot" | "starting" | "reading" | "rendering" | "done";

export interface ExportProgress {
  phase: ExportPhase;
  /** 0 to 1. */
  fraction: number;
}

/** The engine command an export stands for, with its JSON parameters (what `cmd.execute` takes). */
export interface ExportCommand {
  id: "plot" | "exportpdf" | "export";
  params: { [key: string]: unknown };
}

export interface ExportResult {
  blob: Blob;
  /** The file name to save it under. */
  name: string;
  mime: string;
  /** The layout (or `Model`) it shows; empty for DXF. */
  layout: string;
  /** The equivalent engine command (for scripts, automation and the history). */
  command: ExportCommand;
  /** The paper a print-ready PDF (`print: true`) is sized to. */
  paper?: PrintPaper;
}

/** The paper a print-ready PDF is sized to: its first page as it lies on the paper. */
export interface PrintPaper {
  /** Width and height in millimetres (a landscape page is wider than tall). */
  widthMm: number;
  heightMm: number;
  landscape: boolean;
  /** Pages in the file. */
  pages: number;
}

/**
 * What to print: the page setup of the layout (or model space) with these overrides. The plot area,
 * scale, offsets and centring are those of the export options (`area`, `window`, `scale`, `offset`,
 * `center`).
 */
export type PrintOptions = Omit<ExportOptions, "format" | "dpi" | "version" | "binary" | "print">;

/** A print-ready PDF and the paper it is sized to (for the browser's print dialog). */
export interface PrintResult {
  blob: Blob;
  paper: PrintPaper;
  /** The file name (the drawing's title with `.pdf`). */
  name: string;
  /** The layout (or `Model`) it shows. */
  layout: string;
  /** The equivalent engine command (`exportpdf` with `print: true`). */
  command: ExportCommand;
}

/** What `printDrawing` needs: the engine client (or anything that exports the way it does). */
export interface PrintSource {
  exportDrawing(
    options: ExportOptions,
    onProgress?: (p: ExportProgress) => void,
    signal?: AbortSignal,
  ): Promise<ExportResult>;
}

/** A font the editing engine has registered, to register in the export worker too. */
export interface ExportFont {
  name: string;
  aliases: readonly string[];
  /** Where it was fetched from (fetched again, from the browser cache). */
  url?: string;
  /** Its bytes, when it has no URL (a local or uploaded font); copied, never transferred. */
  bytes?: ArrayBuffer;
}

/** What the exporter needs from the editing engine. */
export interface ExportSource {
  /** Every open drawing as DXF (`doc.snapshot`); the buffer is the reply's transferred bytes. */
  snapshot(): Promise<{ value: Snapshot; bytes?: ArrayBuffer }>;
  /** The view of the space being edited (`view.get`). */
  view(): Promise<View>;
  /** The active drawing's shown layout (`null`: model space; `undefined`: no drawing). */
  readonly currentLayout: string | null | undefined;
  /** The active drawing's title. */
  readonly currentTitle: string | undefined;
  /** The fonts registered so far. */
  fonts(): readonly ExportFont[];
}

export interface ExporterOptions {
  /** The worker module (default: the engine worker module, which also serves exports). */
  workerUrl?: string | URL;
  /** The wasm binary (default: next to the worker module). */
  wasmUrl?: string | URL;
  /** Close the export worker after this long without an export, ms (default 30 000). */
  idleMs?: number;
  /** Longest wait for the export worker to start, ms (default 300 000). */
  startupMs?: number;
  /** Fetches a font file (default: `fetch`). */
  fetch?: (url: string) => Promise<Response>;
}

/** Messages the export worker posts (see `exportWorker.ts`). */
export type ExportWorkerMessage =
  | { type: "boot"; phase: string }
  | { type: "ready" }
  | { type: "progress"; id: number; phase: ExportPhase; fraction: number }
  | { type: "done"; id: number; bytes: ArrayBuffer; mime: string; layout: string; paper?: PrintPaper | null }
  | { type: "failed"; id: number; error: ErrorInfo }
  | { type: "crash"; message: string };

/** Messages the export worker takes. */
export type ExportWorkerRequest =
  | { type: "font"; name: string; aliases: string[]; bytes: ArrayBuffer }
  | {
      type: "export";
      id: number;
      name: string;
      bytes: ArrayBuffer;
      offset: number;
      length: number;
      /** `print`: a print-ready PDF (`exportpdf` with `print: true`) answered with its paper. */
      job: { format: ExportFormat | "print"; params: { [key: string]: unknown } };
    };
