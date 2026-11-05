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
 * What part of the space an image export shows: model space `extents` (everything), `display` (the view
 * on screen), `limits` (the drawing limits) or `window` (`window`'s corners); a layout shows its sheet
 * (`layout`).
 */
export type ExportArea = "extents" | "display" | "limits" | "window" | "layout";

export type ExportPoint = readonly [number, number];

export interface ExportOptions {
  format: ExportFormat;
  /** `Model` or a layout's name. Default: the space shown in the active drawing. */
  layout?: string;
  /** Default: `extents` in model space, `layout` in a layout. */
  area?: ExportArea;
  /** The corners of the `window` area (drawing units). */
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
  | { type: "done"; id: number; bytes: ArrayBuffer; mime: string; layout: string }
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
      job: { format: ExportFormat; params: { [key: string]: unknown } };
    };
