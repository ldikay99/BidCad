// The export worker's message loop: the engine worker module started with `init { role: "export" }`
// (see `worker.ts`) runs this instead of the editing engine. It answers `export.ts`:
//
// - `{ type: "font", name, aliases, bytes }`: registers a font for the exports' text;
// - `{ type: "export", id, name, bytes, offset, length, job }`: reads the snapshot (the DXF the editing
//   engine wrote, `bytes[offset .. offset + length]`) and makes the file `job` asks for, posting
//   `progress` on the way and `done` with the file (a transferred buffer) or `failed` with the engine's
//   error.
//
// Exports run one at a time, in the order they arrive. A panic posts `crash` (the wasm panic hook).
import type { ErrorInfo } from "@bidcad/protocol";
import type { ExportPhase, ExportWorkerMessage, ExportWorkerRequest, PrintPaper } from "./export.ts";

/** The wasm-bindgen `Exporter` class (`crates/wasm/src/export_bindings.rs`). */
export interface WasmExporter {
  registerFont(name: string, aliases: string[], bytes: Uint8Array): unknown;
  open(bytes: Uint8Array, name: string): unknown;
  /** `{ bytes: Uint8Array, mime, layout, paper }` (`paper`: a print job's, else null). */
  render(job: unknown): unknown;
  clear(): void;
}

interface Scope {
  onmessage: ((e: MessageEvent) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
}

function errorInfo(e: unknown): ErrorInfo {
  if (typeof e === "object" && e !== null && "code" in e && "message" in e) {
    const info = e as { code: unknown; message: unknown; command?: unknown; reason?: unknown };
    if (typeof info.code === "string" && typeof info.message === "string") {
      return {
        code: info.code as ErrorInfo["code"],
        message: info.message,
        command: typeof info.command === "string" ? info.command : null,
        ...(typeof info.reason === "string" ? { reason: info.reason } : {}),
      };
    }
  }
  return { code: "internal", message: e instanceof Error ? e.message : String(e), command: null };
}

/** A print job's paper as `Exporter.render` answered it (`null` for exports). */
function paperOf(p: unknown): PrintPaper | null {
  if (typeof p !== "object" || p === null) return null;
  const o = p as { widthMm?: unknown; heightMm?: unknown; landscape?: unknown; pages?: unknown };
  if (typeof o.widthMm !== "number" || typeof o.heightMm !== "number") return null;
  return {
    widthMm: o.widthMm,
    heightMm: o.heightMm,
    landscape: o.landscape === true,
    pages: typeof o.pages === "number" ? o.pages : 1,
  };
}

/** The file `Exporter.render` answered, as a buffer of its own (transferable). */
function rendered(r: unknown): {
  bytes: ArrayBuffer;
  mime: string;
  layout: string;
  paper: PrintPaper | null;
} {
  const o = (typeof r === "object" && r !== null ? r : {}) as {
    bytes?: unknown;
    mime?: unknown;
    layout?: unknown;
    paper?: unknown;
  };
  if (!(o.bytes instanceof Uint8Array)) throw new Error("the exporter gave no file");
  const view = o.bytes;
  // A Uint8Array made from the wasm result owns its whole buffer; anything else is copied out.
  const bytes =
    view.byteOffset === 0 && view.byteLength === view.buffer.byteLength && view.buffer instanceof ArrayBuffer
      ? view.buffer
      : view.slice().buffer;
  return {
    bytes,
    mime: typeof o.mime === "string" ? o.mime : "application/octet-stream",
    layout: typeof o.layout === "string" ? o.layout : "",
    paper: paperOf(o.paper),
  };
}

function isRequest(data: unknown): data is ExportWorkerRequest {
  return typeof data === "object" && data !== null && typeof (data as { type?: unknown }).type === "string";
}

/**
 * Answer export requests with `exporter` from now on. `early` holds the messages that arrived while the
 * wasm was loading; they are answered first.
 */
export function startExportLoop(scope: Scope, exporter: WasmExporter, early: readonly unknown[]): void {
  const post = (message: ExportWorkerMessage, transfer: Transferable[] = []) =>
    scope.postMessage(message, transfer);

  const progress = (id: number, phase: ExportPhase, fraction: number) =>
    post({ type: "progress", id, phase, fraction });

  const handle = (data: unknown): void => {
    if (!isRequest(data)) return;
    if (data.type === "font") {
      try {
        exporter.registerFont(data.name, data.aliases, new Uint8Array(data.bytes));
      } catch {
        // Not a usable font: the text of the exports keeps the stroke font for it.
      }
      return;
    }
    if (data.type !== "export") return;
    const { id } = data;
    try {
      progress(id, "reading", 0.2);
      // A view of the moved buffer: the snapshot is not copied again before wasm reads it.
      const view = new Uint8Array(data.bytes, data.offset, data.length);
      exporter.open(view, data.name);
      progress(id, "rendering", 0.55);
      const r = rendered(exporter.render(data.job));
      exporter.clear();
      post({ type: "done", id, bytes: r.bytes, mime: r.mime, layout: r.layout, paper: r.paper }, [r.bytes]);
    } catch (e) {
      try {
        exporter.clear();
      } catch {
        // The instance is gone (a trap); the crash message tells the main thread.
      }
      post({ type: "failed", id, error: errorInfo(e) });
    }
  };

  scope.onmessage = (e: MessageEvent) => handle(e.data);
  post({ type: "ready" });
  for (const data of early) handle(data);
}
