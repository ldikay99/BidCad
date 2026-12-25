// The export worker's client side (see `export.ts` for how an export runs and the types): the options as
// engine commands, and `DrawingExporter`, which starts the export worker on the first export and runs the
// exports one at a time.
import type { ErrorInfo, View } from "@bidcad/protocol";
import { underWay } from "./activity.ts";
import { ExportError, type ExportErrorCode } from "./errors.ts";
import type {
  ExportCommand,
  ExporterOptions,
  ExportFormat,
  ExportOptions,
  ExportPhase,
  ExportPoint,
  ExportProgress,
  ExportResult,
  ExportSource,
  ExportWorkerMessage,
  ExportWorkerRequest,
  PrintOptions,
  PrintPaper,
  PrintResult,
  PrintSource,
} from "./export.ts";

/** What the export worker answers: the file, and a print job's paper. */
interface WorkerFile {
  bytes: ArrayBuffer;
  mime: string;
  layout: string;
  paper: PrintPaper | null;
}

export const EXPORT_FORMATS: readonly ExportFormat[] = ["dxf", "pdf", "png", "svg"];

/** The extension and MIME type of each format. */
export const EXPORT_MIME: Readonly<Record<ExportFormat, string>> = {
  dxf: "application/dxf",
  svg: "image/svg+xml",
  pdf: "application/pdf",
  png: "image/png",
};

/** The file a drawing titled `title` exports to: its stem with the format's extension. */
export function exportFileName(title: string, format: ExportFormat): string {
  const trimmed = title.trim();
  const stem = trimmed.replace(/\.(dxf|dwg|dwt|svg|pdf|png)$/i, "").trim();
  return `${stem === "" ? "Drawing" : stem}.${format}`;
}

const isModel = (layout: string): boolean => layout.toLowerCase() === "model";

/** The model-space rectangle the canvas shows. */
export function displayWindow(view: View): [ExportPoint, ExportPoint] {
  const w = view.viewportWidth;
  const h = view.viewportHeight;
  const aspect = Number.isFinite(w) && Number.isFinite(h) && w > 0 && h > 0 ? w / h : 1;
  const halfH = view.height / 2;
  const halfW = halfH * aspect;
  return [
    [view.center.x - halfW, view.center.y - halfH],
    [view.center.x + halfW, view.center.y + halfH],
  ];
}

/**
 * The engine command an export runs, with its JSON parameters: `exportpdf` for PDF, `plot` with
 * `output: png | svg` for images, `export` with `format: "dxf"` for DXF (plus `version` and `binary`,
 * which the export worker honours as SAVEAS does). `layout` must be resolved
 * (`Model` or a layout name).
 *
 * The plot area: model space plots `area` (default `extents`). A layout given an `area` plots it for this
 * export only (`layout`: the whole sheet; `extents`, `display`, `limits`, `window`: that part of the sheet),
 * without changing its page setup; without one it plots its page setup's own area. The `display` area
 * stays `plotArea: "display"` here (the editing engine knows its view); the export worker gets model
 * space's display as a window (`workerParams`).
 */
export function exportCommand(options: ExportOptions, layout: string): ExportCommand {
  if (options.format === "dxf") {
    const params: { [key: string]: unknown } = { format: "dxf" };
    if (options.version !== undefined) params.version = options.version;
    if (options.binary === true) params.binary = true;
    return { id: "export", params };
  }
  const params: { [key: string]: unknown } = { layout };
  if (options.format !== "pdf") params.output = options.format;
  const model = isModel(layout);
  const area = options.area ?? (model ? "extents" : undefined);
  if (model && area === "layout")
    throw new ExportError(
      "bad-params",
      "Model space has no sheet: export its extents, display, limits or a window.",
    );
  if (area !== undefined) {
    params.plotArea = area;
    if (area === "window") {
      if (options.window === undefined)
        throw new ExportError("bad-params", "A window export needs the window's two corners.");
      params.window = options.window.map((p) => [p[0], p[1]]);
    }
  }
  if (options.paper !== undefined && options.paper !== "") params.paper = options.paper;
  if (options.landscape !== undefined) params.landscape = options.landscape;
  if (options.scale === "fit") {
    params.fit = true;
  } else if (options.scale !== undefined) {
    params.fit = false;
    params.scale = options.scale;
  }
  if (options.lineweights !== undefined) params.lineweights = options.lineweights;
  if (options.plotStyleTable !== undefined && options.plotStyleTable !== "")
    params.plotStyleTable = options.plotStyleTable;
  if (options.plotTransparency !== undefined) params.plotTransparency = options.plotTransparency;
  if (options.upsideDown !== undefined) params.upsideDown = options.upsideDown;
  // A plotter's papers and margins size a PDF; an image keeps the format asked for (a plotter would
  // replace it with its own output).
  if (options.device !== undefined && options.device !== "") {
    if (options.format !== "pdf")
      throw new ExportError("bad-params", "A plotter can only be chosen for a PDF.");
    params.device = options.device;
  }
  if (model && options.center !== undefined) params.center = options.center;
  if (model && options.offset !== undefined) params.offset = [options.offset[0], options.offset[1]];
  if (options.format === "png" && options.dpi !== undefined) params.resolution = options.dpi;
  if (options.print === true) {
    if (options.format !== "pdf") throw new ExportError("bad-params", "Only a PDF can be printed.");
    params.print = true;
  }
  return { id: options.format === "pdf" ? "exportpdf" : "plot", params };
}

/**
 * A print-ready PDF of the active drawing, made in the export worker: sized to the page setup (paper,
 * orientation, plot area, scale, offsets, centring and plot style table, with `options` overriding
 * them) and printed at 100 %. Resolves with the file and the paper it is sized to, for the browser's
 * print dialog; rejects with `ExportError` as `exportDrawing` does.
 */
export async function printDrawing(
  engine: PrintSource,
  options: PrintOptions = {},
  onProgress?: (p: ExportProgress) => void,
  signal?: AbortSignal,
): Promise<PrintResult> {
  const r = await engine.exportDrawing({ ...options, format: "pdf", print: true }, onProgress, signal);
  if (r.paper === undefined)
    throw new ExportError("failed", "The print file came back without its paper size.");
  return { blob: r.blob, paper: r.paper, name: r.name, layout: r.layout, command: r.command };
}

function codeOf(info: ErrorInfo): ExportErrorCode {
  switch (info.code) {
    case "badParams":
    case "unknownCommand":
    case "protocol":
      return "bad-params";
    case "noDocument":
      return "no-drawing";
    case "tooLarge":
      return "too-large";
    default:
      return "failed";
  }
}

/**
 * What the export worker is asked for: the format, and the command's parameters with model space's view
 * resolved. A layout's `display` stays as it is: the export worker has no view of the editing engine's
 * sheet, so it plots the view the drawing saved for that layout, or the whole sheet when it saved none
 * (as PLOT does for a layout that was never shown).
 */
export function workerParams(command: ExportCommand, view: View | null): { [key: string]: unknown } {
  const params = { ...command.params };
  const layout = typeof params.layout === "string" ? params.layout : "Model";
  if (params.plotArea === "display" && isModel(layout)) {
    if (view === null)
      throw new ExportError("bad-params", "The display can only be exported while model space is shown.");
    params.plotArea = "window";
    params.window = displayWindow(view);
  }
  return params;
}

function isWorkerMessage(data: unknown): data is ExportWorkerMessage {
  return typeof data === "object" && data !== null && typeof (data as { type?: unknown }).type === "string";
}

interface Running {
  id: number;
  resolve: (r: WorkerFile) => void;
  reject: (e: Error) => void;
  progress: (p: ExportProgress) => void;
}

/** Those of `ExportPhase` before it is done. */
const PHASES = 4;

/**
 * The export worker and the exports it runs, one at a time (later ones wait their turn). Created by
 * `EngineClient.exportDrawing`; usable on its own with any `ExportSource`.
 */
export class DrawingExporter {
  readonly #source: ExportSource;
  readonly #options: ExporterOptions;
  #worker: Worker | null = null;
  #up: Promise<void> | null = null;
  #sentFonts = new Set<string>();
  #running: Running | null = null;
  #nextId = 1;
  #queue: Promise<unknown> = Promise.resolve();
  #idle: ReturnType<typeof setTimeout> | null = null;
  #closed = false;

  constructor(source: ExportSource, options: ExporterOptions = {}) {
    this.#source = source;
    this.#options = options;
  }

  /** The export worker is running (between an export and its idle timeout). */
  get active(): boolean {
    return this.#worker !== null;
  }

  /**
   * Export the active drawing. Resolves with the file as a `Blob`; rejects with `ExportError` (`aborted`
   * when `signal` fires: the export worker is stopped at once).
   */
  exportDrawing(
    options: ExportOptions,
    onProgress?: (p: ExportProgress) => void,
    signal?: AbortSignal,
  ): Promise<ExportResult> {
    const run = async () => {
      // Each phase that is behind it is a piece of work done.
      const work = underWay("file");
      work.plan(PHASES);
      let phase: ExportPhase | null = null;
      const told = (p: ExportProgress) => {
        if (phase !== null && phase !== p.phase) work.step();
        phase = p.phase;
        onProgress?.(p);
      };
      try {
        return await this.#export(options, told, signal);
      } finally {
        work.end();
      }
    };
    const next = this.#queue.then(run, run);
    this.#queue = next.catch(() => undefined);
    return next;
  }

  /** Stop the export worker for good (a running export is rejected as `aborted`). */
  terminate(): void {
    this.#closed = true;
    this.#stop(new ExportError("aborted", "The export was cancelled."));
  }

  async #export(
    options: ExportOptions,
    onProgress: ((p: ExportProgress) => void) | undefined,
    signal: AbortSignal | undefined,
  ): Promise<ExportResult> {
    const progress = (phase: ExportPhase, fraction: number) => {
      try {
        onProgress?.({ phase, fraction });
      } catch {
        // A failing listener must not stop the export.
      }
    };
    if (this.#closed) throw new ExportError("aborted", "The exporter was shut down.");
    if (signal?.aborted) throw new ExportError("aborted", "The export was cancelled.");
    if (!(EXPORT_FORMATS as readonly string[]).includes(options.format)) {
      throw new ExportError(
        "bad-params",
        `Cannot export as \`${String(options.format)}\`: choose DXF, PDF, PNG or SVG.`,
      );
    }
    const current = this.#source.currentLayout;
    if (current === undefined) throw new ExportError("no-drawing", "No drawing is open.");
    const layout = options.layout ?? current ?? "Model";
    const command = exportCommand(options, layout);
    const name = options.name ?? exportFileName(this.#source.currentTitle ?? "", options.format);
    this.#cancelIdle();

    progress("snapshot", 0);
    let view: View | null = null;
    if (command.params.plotArea === "display" && current === null && isModel(layout)) {
      view = await this.#source.view();
    }
    const params = workerParams(command, view);
    const snap = await this.#source.snapshot();
    const part = snap.value.docs.find((d) => d.index === snap.value.active);
    const bytes = snap.bytes;
    if (part === undefined || bytes === undefined) throw new ExportError("no-drawing", "No drawing is open.");
    if (signal?.aborted) throw new ExportError("aborted", "The export was cancelled.");

    progress("starting", 0.1);
    await this.#start(signal);
    await this.#sendFonts();
    if (signal?.aborted) throw new ExportError("aborted", "The export was cancelled.");

    const worker = this.#worker;
    if (worker === null) throw new ExportError("crashed", "The export worker stopped.");
    const id = this.#nextId++;
    const result = await new Promise<WorkerFile>((resolve, reject) => {
      const onAbort = () => this.#stop(new ExportError("aborted", "The export was cancelled."));
      signal?.addEventListener("abort", onAbort, { once: true });
      const done = () => signal?.removeEventListener("abort", onAbort);
      this.#running = {
        id,
        resolve: (r) => {
          done();
          resolve(r);
        },
        reject: (e) => {
          done();
          reject(e);
        },
        progress: (p) => progress(p.phase, p.fraction),
      };
      const request: ExportWorkerRequest = {
        type: "export",
        id,
        name: part.name,
        bytes,
        offset: part.offset,
        length: part.length,
        // A print-ready PDF is its own job: the worker answers with the paper too.
        job: { format: params.print === true ? "print" : options.format, params },
      };
      try {
        // The snapshot is moved, not copied: the editing engine's buffer is detached here.
        worker.postMessage(request, [bytes]);
      } catch (e) {
        this.#running = null;
        done();
        reject(new ExportError("failed", e instanceof Error ? e.message : String(e)));
      }
    });
    progress("done", 1);
    this.#armIdle();
    const out: ExportResult = {
      blob: new Blob([result.bytes], { type: result.mime }),
      name,
      mime: result.mime,
      layout: result.layout,
      command,
    };
    if (result.paper !== null) out.paper = result.paper;
    return out;
  }

  /** Start the export worker (once until it stops). */
  #start(signal: AbortSignal | undefined): Promise<void> {
    if (this.#up !== null) return this.#up;
    const custom = this.#options.workerUrl;
    // The engine worker module serves exports too (`init` with `role: "export"`): the same script and
    // wasm, already in the browser's cache. Written as `new Worker(new URL(<literal>, import.meta.url))`
    // so bundlers emit it once, as its own same-origin file.
    const worker =
      custom === undefined
        ? new Worker(new URL("./worker.ts", import.meta.url), { type: "module", name: "bidcad-export" })
        : new Worker(custom, { type: "module", name: "bidcad-export" });
    this.#worker = worker;
    this.#sentFonts = new Set();
    const up = new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => {
        reject(new ExportError("crashed", "The export worker did not start."));
        this.#stop(new ExportError("crashed", "The export worker did not start."));
      }, this.#options.startupMs ?? 300_000);
      const onAbort = () => {
        clearTimeout(timer);
        reject(new ExportError("aborted", "The export was cancelled."));
        this.#stop(new ExportError("aborted", "The export was cancelled."));
      };
      signal?.addEventListener("abort", onAbort, { once: true });
      worker.onmessage = (e: MessageEvent) => {
        const data: unknown = e.data;
        if (!isWorkerMessage(data)) return;
        if (data.type === "ready") {
          clearTimeout(timer);
          signal?.removeEventListener("abort", onAbort);
          worker.onmessage = (ev: MessageEvent) => this.#onMessage(worker, ev.data);
          resolve();
        } else if (data.type === "crash") {
          clearTimeout(timer);
          signal?.removeEventListener("abort", onAbort);
          reject(new ExportError("crashed", data.message));
          this.#stop(new ExportError("crashed", data.message));
        }
      };
      worker.onerror = (e: ErrorEvent) => {
        clearTimeout(timer);
        const message = e.message || "The export worker could not start.";
        reject(new ExportError("crashed", message));
        this.#stop(new ExportError("crashed", message));
      };
      const init: { type: "init"; role: "export"; wasmUrl?: string } = { type: "init", role: "export" };
      if (this.#options.wasmUrl !== undefined) init.wasmUrl = String(this.#options.wasmUrl);
      worker.postMessage(init);
    });
    this.#up = up;
    return up;
  }

  /** Register the editing engine's fonts the export worker does not have yet. */
  async #sendFonts(): Promise<void> {
    const worker = this.#worker;
    if (worker === null) return;
    const doFetch = this.#options.fetch ?? ((url: string) => fetch(url));
    for (const font of this.#source.fonts()) {
      if (this.#sentFonts.has(font.name)) continue;
      this.#sentFonts.add(font.name);
      let bytes: ArrayBuffer | undefined;
      try {
        if (font.bytes !== undefined) bytes = font.bytes.slice(0);
        else if (font.url !== undefined) {
          const r = await doFetch(font.url);
          if (r.ok) bytes = await r.arrayBuffer();
        }
      } catch {
        // The text of the export keeps the stroke font for it.
      }
      if (bytes === undefined || this.#worker !== worker) continue;
      const request: ExportWorkerRequest = {
        type: "font",
        name: font.name,
        aliases: [...font.aliases],
        bytes,
      };
      worker.postMessage(request, [bytes]);
    }
  }

  #onMessage(worker: Worker, data: unknown): void {
    if (worker !== this.#worker || !isWorkerMessage(data)) return;
    const running = this.#running;
    switch (data.type) {
      case "progress":
        if (running?.id === data.id) running.progress({ phase: data.phase, fraction: data.fraction });
        break;
      case "done":
        if (running?.id === data.id) {
          this.#running = null;
          running.resolve({
            bytes: data.bytes,
            mime: data.mime,
            layout: data.layout,
            paper: data.paper ?? null,
          });
        }
        break;
      case "failed":
        if (running?.id === data.id) {
          this.#running = null;
          running.reject(new ExportError(codeOf(data.error), data.error.message, data.error));
        }
        break;
      case "crash":
        this.#stop(new ExportError("crashed", `The export stopped: ${data.message}`));
        break;
      default:
        break;
    }
  }

  /** Terminate the export worker, rejecting the export it runs with `error`. */
  #stop(error: ExportError): void {
    this.#cancelIdle();
    const worker = this.#worker;
    this.#worker = null;
    this.#up = null;
    if (worker !== null) {
      worker.onmessage = null;
      worker.onerror = null;
      worker.terminate();
    }
    const running = this.#running;
    this.#running = null;
    running?.reject(error);
  }

  #armIdle(): void {
    this.#cancelIdle();
    if (this.#worker === null) return;
    // The export worker's memory (a large drawing's high-water mark) goes back to the system when idle.
    this.#idle = setTimeout(() => {
      this.#idle = null;
      if (this.#running === null) this.#stop(new ExportError("aborted", "The export worker was closed."));
    }, this.#options.idleMs ?? 30_000);
  }

  #cancelIdle(): void {
    if (this.#idle !== null) clearTimeout(this.#idle);
    this.#idle = null;
  }
}
