// PDF plans in the browser: a file is opened by a worker of its own, which lists its sheets and draws small
// pictures of them. The file stays on this computer; the module comes with the first one that is opened.
import type { PdfImported, PdfImportOptions, PdfProgress, PdfSheet, PdfSheets } from "@bidcad/protocol";
import type { EngineClient } from "../client.ts";
import type { PdfWorkerMessage, PdfWorkerRequest } from "./messages.ts";

export type PdfErrorCode =
  /** Not a PDF file, or too damaged to read. */
  | "not-pdf"
  | "damaged"
  /** It asks for a password; the one given is wrong; a protection that is not known. */
  | "password"
  | "wrong-password"
  | "protection"
  | "too-large"
  | "no-sheet"
  /** This sheet cannot be read. */
  | "sheet"
  /** The person stopped it, or closed the file. */
  | "stopped"
  /** The reader stopped working on it. */
  | "crashed"
  /** This version cannot do it yet. */
  | "not-ready"
  | "failed";

/** Why a PDF file or a sheet of it cannot be read: `message` is for people. */
export class PdfError extends Error {
  override readonly name = "PdfError";
  readonly code: PdfErrorCode;
  constructor(code: PdfErrorCode, message: string) {
    super(message);
    this.code = code;
  }
}

export interface PdfOpenOptions {
  /** Of a protected file: ask for it when opening fails with `password` or `wrong-password`. */
  password?: string;
  signal?: AbortSignal;
  /** For hosts that serve the worker or the module elsewhere, and for tests. */
  createWorker?: () => Worker;
  workerUrl?: string | URL;
  wasmUrl?: string | URL;
}

/** A small picture of a sheet. */
export interface PdfPixels {
  width: number;
  height: number;
  rgba: Uint8ClampedArray<ArrayBuffer>;
}

export interface PdfRequestOptions {
  signal?: AbortSignal;
  /** The share of this sheet that is done, 0 to 1. */
  onProgress?: (share: number) => void;
}

export interface PdfConvertOptions {
  signal?: AbortSignal;
  onProgress?: (progress: PdfProgress) => void;
}

/** What to convert; what is not said is as in the Rust type: layers `auto`, nothing left out, parts separate. */
export type PdfConvertRequest = Pick<PdfImportOptions, "sheets"> & Partial<PdfImportOptions>;

type Answer = Exclude<PdfWorkerMessage, { type: "refused" | "progress" | "stage" }>;
type Question = Exclude<PdfWorkerRequest, { type: "open" }>;

interface Order {
  ask: Question;
  onProgress: ((share: number) => void) | undefined;
  onStage: ((progress: PdfProgress) => void) | undefined;
  done(a: Answer): void;
  failed(e: PdfError): void;
}

const stopped = () => new PdfError("stopped", "Stopped.");

/** Open a PDF file. Rejects with `PdfError`. */
export async function openPdf(
  file: Blob | Uint8Array<ArrayBuffer>,
  options: PdfOpenOptions = {},
): Promise<PdfReader> {
  const reader = new PdfReader(file instanceof Blob ? file : new Blob([file]), options);
  try {
    await reader.ready();
  } catch (e) {
    reader.close();
    throw e;
  }
  return reader;
}

export interface PdfPlaceOptions {
  /** The file's name: pictures of its sheets are named after it. */
  name?: string;
  /** Lower left corner of the first sheet, drawing units; without it, beside what is there. */
  place?: [number, number];
}

let placed = 0;

/** Put a converted plan (`PdfReader.convert`) into the drawing: one undo. Its buffer is transferred. */
export async function placePdfPlan(
  engine: Pick<EngineClient, "vfsPut" | "execute" | "releaseFile">,
  plan: ArrayBuffer,
  options: PdfPlaceOptions = {},
): Promise<PdfImported> {
  const path = `/imports/pdf-${Date.now().toString(36)}-${++placed}.plan`;
  await engine.vfsPut(path, plan);
  try {
    return (await engine.execute("pdf.import", { ...options, plan: path })).value as unknown as PdfImported;
  } finally {
    engine.releaseFile(path);
  }
}

/** An open PDF file. Close it when it is not needed: its worker holds the file in memory. */
export class PdfReader {
  readonly #file: Blob;
  readonly #options: PdfOpenOptions;
  #worker: Worker | null = null;
  #opening: Promise<PdfSheets> | null = null;
  #about: PdfSheets = { count: 0, sheets: [], layers: [] };
  #serial = 0;
  #current: Order | null = null;
  #waiting: Order[] = [];
  #closed = false;

  /** Use `openPdf`. */
  constructor(file: Blob, options: PdfOpenOptions) {
    this.#file = file;
    this.#options = options;
  }

  /** Its title, how many sheets it has and its layers; `sheets` is empty. */
  get about(): PdfSheets {
    return this.#about;
  }

  /** @internal */
  async ready(): Promise<void> {
    this.#about = await this.#open(this.#options.signal);
  }

  /** What a sheet is: number, title, size, kind. `sheet` 1 is the first. */
  async sheet(sheet: number, options: PdfRequestOptions = {}): Promise<PdfSheet> {
    const a = await this.#ask({ type: "sheet", id: ++this.#serial, sheet }, options, false);
    if (a.type !== "sheet") throw new PdfError("failed", "The PDF reader answered something else.");
    return a.sheet;
  }

  /**
   * All sheets, one after the other: each is passed on as soon as it is known. A sheet that brings the reader
   * down comes with the reason in its `problem`.
   */
  async sheets(
    onSheet?: (sheet: PdfSheet, done: number, of: number) => void,
    options: PdfRequestOptions = {},
  ): Promise<PdfSheets> {
    const of = this.#about.count;
    const sheets: PdfSheet[] = [];
    for (let n = 1; n <= of; n++) {
      let found: PdfSheet;
      try {
        found = await this.sheet(n, {
          ...options,
          onProgress: (share) => options.onProgress?.((n - 1 + share) / of),
        });
      } catch (e) {
        if (!(e instanceof PdfError) || e.code !== "crashed") throw e;
        found = {
          sheet: n,
          label: String(n),
          width: 0,
          height: 0,
          kind: "empty",
          lines: 0,
          texts: 0,
          pictures: 0,
          objects: 0,
          scales: [],
          problem: e.message,
          problemCode: "unreadable",
        };
      }
      sheets.push(found);
      onSheet?.(found, n, of);
      options.onProgress?.(n / of);
    }
    return { ...this.#about, sheets };
  }

  /** A small picture of a sheet, its longer side `side` pixels (4096 at most). It comes before what else waits. */
  async picture(sheet: number, side: number, options: PdfRequestOptions = {}): Promise<PdfPixels> {
    const a = await this.#ask(
      { type: "picture", id: ++this.#serial, sheet, side: Math.round(side) },
      options,
      true,
    );
    if (a.type !== "picture") throw new PdfError("failed", "The PDF reader answered something else.");
    return { width: a.width, height: a.height, rgba: new Uint8ClampedArray(a.pixels) };
  }

  /**
   * Convert sheets to objects: the converted plan as bytes, which `placePdfPlan` puts into the drawing. Aborting
   * `signal` ends it at once (its worker goes; the next question opens the file again).
   */
  async convert(request: PdfConvertRequest, options: PdfConvertOptions = {}): Promise<ArrayBuffer> {
    const all: PdfImportOptions = { layers: "auto", leaveOut: [], separate: true, ...request };
    const { signal, onProgress } = options;
    const ask: Question = { type: "convert", id: ++this.#serial, options: all };
    const a = await this.#ask(ask, signal ? { signal } : {}, false, onProgress);
    if (a.type !== "convert") throw new PdfError("failed", "The PDF reader answered something else.");
    return a.plan;
  }

  /** Free its memory. What still waits is refused with `stopped`. */
  close(): void {
    this.#closed = true;
    this.#stop();
    const left = [this.#current, ...this.#waiting.splice(0)];
    this.#current = null;
    for (const o of left) o?.failed(stopped());
  }

  #stop(): void {
    this.#worker?.terminate();
    this.#worker = null;
    this.#opening = null;
  }

  #ask(
    ask: Question,
    options: PdfRequestOptions,
    first: boolean,
    onStage?: (progress: PdfProgress) => void,
  ): Promise<Answer> {
    const { signal, onProgress } = options;
    if (this.#closed || signal?.aborted) return Promise.reject(stopped());
    return new Promise((done, failed) => {
      const leave = () => {
        // What the worker is at goes on, unheard: it is short, and opening the file again is not.
        const at = this.#waiting.indexOf(order);
        if (at >= 0) this.#waiting.splice(at, 1);
        order.onProgress = undefined;
        order.onStage = undefined;
        if (ask.type === "convert" && this.#current === order) {
          // A conversion can be long: the worker that is at it goes.
          this.#current = null;
          this.#stop();
          void this.#next();
        }
        failed(stopped());
      };
      const over = () => signal?.removeEventListener("abort", leave);
      const order: Order = {
        ask,
        onProgress,
        onStage,
        done: (a) => {
          over();
          done(a);
        },
        failed: (e) => {
          over();
          failed(e);
        },
      };
      signal?.addEventListener("abort", leave, { once: true });
      if (first) {
        // Pictures before descriptions, in their own order.
        const at = this.#waiting.findIndex((o) => o.ask.type !== "picture");
        this.#waiting.splice(at < 0 ? this.#waiting.length : at, 0, order);
      } else this.#waiting.push(order);
      void this.#next();
    });
  }

  async #next(): Promise<void> {
    if (this.#current !== null || this.#closed) return;
    const order = this.#waiting.shift();
    if (order === undefined) return;
    this.#current = order;
    try {
      // Again after a fault.
      if (this.#worker === null) await this.#open(undefined);
      this.#worker?.postMessage(order.ask);
    } catch (e) {
      // A fault has told it already, and the next one may be on.
      if (this.#current === order)
        this.#over((o) => o.failed(e instanceof PdfError ? e : new PdfError("failed", String(e))));
    }
  }

  #over(tell: (o: Order) => void): void {
    const o = this.#current;
    this.#current = null;
    if (o !== null) tell(o);
    void this.#next();
  }

  #open(signal: AbortSignal | undefined): Promise<PdfSheets> {
    if (this.#opening !== null) return this.#opening;
    if (signal?.aborted) return Promise.reject(stopped());
    this.#opening = new Promise((done, failed) => {
      const worker = this.#newWorker();
      this.#worker = worker;
      const id = ++this.#serial;
      const abort = () => {
        this.#stop();
        failed(stopped());
      };
      signal?.addEventListener("abort", abort, { once: true });
      const crashed = (message: string) => {
        if (this.#worker !== worker) return;
        this.#stop();
        const e = new PdfError("crashed", message);
        failed(e);
        this.#over((o) => o.failed(e));
      };
      worker.onerror = (e) => {
        e.preventDefault?.();
        crashed(
          "The PDF reader stopped: something in the file is damaged or needs more memory than there is.",
        );
      };
      worker.onmessageerror = () => crashed("The PDF reader could not be understood.");
      worker.onmessage = (e: MessageEvent<PdfWorkerMessage>) => {
        if (this.#worker !== worker) return;
        const m = e.data;
        if (m.id === id) {
          signal?.removeEventListener("abort", abort);
          if (m.type === "open") done(m.file);
          else if (m.type === "refused") {
            this.#stop();
            failed(new PdfError(m.code as PdfErrorCode, m.message));
          }
          return;
        }
        if (this.#current?.ask.id !== m.id) return;
        if (m.type === "progress") this.#current.onProgress?.(m.share);
        else if (m.type === "stage") this.#current.onStage?.(m.progress);
        else if (m.type === "refused") {
          const e = new PdfError(m.code as PdfErrorCode, m.message);
          this.#over((o) => o.failed(e));
        } else this.#over((o) => o.done(m));
      };
      const { password, wasmUrl } = this.#options;
      const message: PdfWorkerRequest = {
        type: "open",
        id,
        file: this.#file,
        ...(password !== undefined ? { password } : {}),
        ...(wasmUrl !== undefined ? { wasmUrl: String(wasmUrl) } : {}),
      };
      worker.postMessage(message);
    });
    // Whoever waits for it hears it; nobody else has to.
    this.#opening.catch(() => {});
    return this.#opening;
  }

  #newWorker(): Worker {
    const { createWorker, workerUrl } = this.#options;
    // The literal form, so bundlers emit the worker (see `client.ts`).
    return (
      createWorker?.() ??
      (workerUrl === undefined
        ? new Worker(new URL("./pdfWorker.ts", import.meta.url), { type: "module", name: "bidcad-pdf" })
        : new Worker(workerUrl, { type: "module", name: "bidcad-pdf" }))
    );
  }
}
