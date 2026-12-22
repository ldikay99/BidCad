// Realistic renders: the engine sends the scene once, a pool of workers traces it in tiles, and one more
// worker gathers them into the picture. The page and the engine stay free; everything ends with the render.
import type { ExtMethod } from "@bidcad/protocol";
import type { EngineClient } from "./client.ts";
import { EngineError } from "./errors.ts";

/** What the workers are told. */
export type RenderWorkerRequest =
  | { type: "open"; scene: ArrayBuffer; options: TraceOptions; jobs: boolean; wasmUrl?: string }
  | { type: "tile"; id: number; job: Tile }
  | { type: "merge"; part: ArrayBuffer }
  | { type: "preview"; side: number }
  | { type: "finish"; denoise: boolean };

export type RenderWorkerMessage =
  /** The path tracer is there; reading the scene, which takes longer, comes next. */
  | { type: "loaded" }
  | { type: "open"; width: number; height: number; jobs: Uint32Array }
  | { type: "refused"; message: string }
  | { type: "tile"; id: number; part: ArrayBuffer }
  | { type: "preview"; samples: number; image: ImageBitmap | null }
  | { type: "finish"; samples: number; blob: Blob; image: ImageBitmap | null }
  | { type: "crash"; message: string };

/** x, y, width, height, first sample, end sample. */
type Tile = [number, number, number, number, number, number];

interface TraceOptions {
  width: number;
  height: number;
  samples: number;
  seed: number;
  fixedExposure: boolean;
}

export interface Render3dOptions {
  /** A camera of the drawing, by name or handle. Default: what the 3D view shows (its active camera in 2D). */
  camera?: string;
  /** Pixels (default: the drawing's render settings). Give one and the other follows the drawing's shape. */
  width?: number;
  height?: number;
  /** Samples per pixel: more is cleaner and slower (default: the drawing's). */
  samples?: number;
  /** Clean the grain of the finished picture (default true). */
  denoise?: boolean;
  /** Leave out what the 3D view hides (default true). */
  hidden?: boolean;
  /** The same brightness for every picture instead of one measured from it. */
  fixedExposure?: boolean;
  /** The same number gives the same picture, bit for bit (default 1). */
  seed?: number;
  /** Workers that trace (default `defaultRenderWorkers()`). */
  workers?: number;
  /** Longest side of the previews, pixels (default 1600; 0: none). */
  previewSize?: number;
  /** Shortest time between previews, ms (default 700). */
  previewEveryMs?: number;
  /** Stop the render, like `cancel()`. */
  signal?: AbortSignal;
  /** The worker module and the wasm (default: this package's). */
  workerUrl?: string | URL;
  wasmUrl?: string | URL;
  /** How a worker is made (tests). */
  createWorker?: () => Worker;
}

export type Render3dState =
  /** The engine makes the scene and the workers read it. */
  | "preparing"
  | "rendering"
  | "paused"
  /** Denoising and writing the file. */
  | "finishing"
  | "done"
  | "failed"
  | "cancelled";

export interface Render3dProgress {
  state: Render3dState;
  /** 0 to 1: the tracing. */
  fraction: number;
  /**
   * How far preparing is: the scene made, then every worker with its path tracer loaded and with the
   * scene read. `total` is 0 while the engine makes the scene.
   */
  prepared: { done: number; total: number };
  /** Samples every pixel has, of `samples`. */
  samplesDone: number;
  samples: number;
  width: number;
  height: number;
  /** Workers tracing now. */
  workers: number;
  /** Time spent tracing (pauses do not count), and what is left at this pace (`null`: not known yet). */
  elapsedMs: number;
  remainingMs: number | null;
}

export interface Render3dPreview {
  /** The caller closes it (`image.close()`) when it is drawn. */
  image: ImageBitmap;
  samples: number;
}

export interface Render3dResult {
  /** The picture as a PNG file. */
  blob: Blob;
  /** The same to draw (`null` when the browser has no bitmaps this large). The caller closes it. */
  image: ImageBitmap | null;
  width: number;
  height: number;
  /** Samples every pixel has: fewer than asked for after `stop()`. */
  samples: number;
  elapsedMs: number;
  /** The camera's name (empty: the view's own). */
  camera: string;
}

export type Render3dErrorCode =
  /** `cancel()`, or the signal. */
  | "cancelled"
  /** The size or the scene needs more memory than there is. */
  | "too-large"
  /** Nothing to render, or no such camera, or options that make no sense. */
  | "bad-params"
  /** The workers stopped again and again, or could not start. */
  | "crashed";

export class Render3dError extends Error {
  override readonly name = "Render3dError";
  readonly code: Render3dErrorCode;
  constructor(code: Render3dErrorCode, message: string) {
    super(message);
    this.code = code;
  }
}

export interface RenderJob {
  /** The picture; rejects with `Render3dError`. */
  readonly result: Promise<Render3dResult>;
  readonly progress: Render3dProgress;
  /** At most a few times a second, and on every change of state. */
  onProgress(l: (p: Render3dProgress) => void): () => void;
  /** The picture so far, sharper every time. Without a listener no previews are made. */
  onPreview(l: (p: Render3dPreview) => void): () => void;
  /** Tiles being traced are finished; nothing new starts. */
  pause(): void;
  resume(): void;
  /** Finish now with the samples there are. */
  stop(): void;
  /** Throw it away. */
  cancel(): void;
}

/** The engine, as far as renders need it. */
export type RenderSource = Pick<EngineClient, "ext">;

/** Longest side, as the path tracer has it. */
const MAX_SIDE = 16_384;
const MAX_SAMPLES = 65_536;
/** Memory of the picture while it is gathered and cleaned, bytes per pixel. */
const PIXEL_BYTES = 176;
/** What a wasm module may use of its 4 GB, with room for the scene. */
const MAX_PICTURE_BYTES = 2.6e9;
/** Memory of a scene in a worker, per byte sent (the search tree over its triangles). */
const SCENE_FACTOR = 5;
const MAX_WORKERS = 8;
/** Restarts of workers before the render goes on with fewer. */
const MAX_RESTARTS = 4;
/** A worker this long silent over one tile is dead, ms. */
const STALLED_MS = 300_000;
const TICK_MS = 250;

/** The device's memory in bytes, as far as it says (browsers never say more than 8 GB). */
function deviceMemory(): number {
  const gb = (globalThis.navigator as { deviceMemory?: number } | undefined)?.deviceMemory;
  return (typeof gb === "number" && gb > 0 ? gb : 8) * 2 ** 30;
}

/** Workers for a scene of so many bytes: the cores less two, fewer on small devices. */
export function defaultRenderWorkers(sceneBytes = 0, cores?: number, memory = deviceMemory()): number {
  const n = cores ?? globalThis.navigator?.hardwareConcurrency ?? 4;
  const small = memory <= 2 * 2 ** 30 ? 1 : memory <= 4 * 2 ** 30 ? 2 : MAX_WORKERS;
  // The copies of the scene together take a quarter of the memory at most.
  const fit = Math.floor(memory / 4 / Math.max(1, sceneBytes * SCENE_FACTOR + 8e6));
  return Math.max(1, Math.min(n - 2, small, fit, MAX_WORKERS));
}

/** The size to render, or why not. */
export function renderSize(
  options: Pick<Render3dOptions, "width" | "height">,
  own: { width: number; height: number },
  memory = deviceMemory(),
): { width: number; height: number } {
  const shape = own.width / own.height;
  const width = Math.round(
    options.width ?? (options.height !== undefined ? options.height * shape : own.width),
  );
  const height = Math.round(
    options.height ?? (options.width !== undefined ? options.width / shape : own.height),
  );
  if (!(width >= 1 && height >= 1 && Number.isFinite(width * height)))
    throw new Render3dError("bad-params", "The size must be at least 1 pixel each way.");
  const most = Math.floor(Math.min(MAX_PICTURE_BYTES, memory / 2) / PIXEL_BYTES);
  if (width > MAX_SIDE || height > MAX_SIDE || width * height > most) {
    const k = Math.min(Math.sqrt(most / (width * height)), MAX_SIDE / width, MAX_SIDE / height);
    const fits = `${Math.floor(width * k)} x ${Math.floor(height * k)}`;
    throw new Render3dError(
      "too-large",
      `${width} x ${height} pixels need more memory than there is here: up to ${fits} fits.`,
    );
  }
  return { width, height };
}

interface Tracer {
  worker: Worker;
  loaded: boolean;
  ready: boolean;
  /** Index of the tile it works on, and since when. */
  tile: number | null;
  since: number;
}

/** Start a realistic render of the 3D model. */
export function render3d(engine: RenderSource, options: Render3dOptions = {}): RenderJob {
  return new Job(engine, options);
}

class Job implements RenderJob {
  readonly result: Promise<Render3dResult>;
  readonly #options: Render3dOptions;
  readonly #progressListeners = new Set<(p: Render3dProgress) => void>();
  readonly #previewListeners = new Set<(p: Render3dPreview) => void>();
  #resolve: (r: Render3dResult) => void = () => undefined;
  #reject: (e: Render3dError) => void = () => undefined;
  #state: Render3dState = "preparing";

  #scene: ArrayBuffer = new ArrayBuffer(0);
  #camera = "";
  #trace: TraceOptions = { width: 0, height: 0, samples: 0, seed: 1, fixedExposure: false };
  #tracers = new Set<Tracer>();
  #film: Worker | null = null;
  /** Steps of the film's worker that are done (of 2), and how many workers were asked for. */
  #filmSteps = 0;
  #asked = 0;
  #filmBusy = false;
  #filmRestarted = false;
  #restarts = 0;
  #lastCrash = "";

  #tiles: Tile[] = [];
  /** Tiles to do, the next one last. */
  #todo: number[] = [];
  readonly #failures = new Map<number, number>();
  /** Pixel samples: merged, and of the whole render. */
  #done = 0;
  #total = 0;
  /** Tiles missing from each pass, and the samples each brings the picture to. */
  #passes: { end: number; left: number }[] = [];
  #samplesDone = 0;

  #active = 0;
  #startedAt: number | null = null;
  #timer: ReturnType<typeof setInterval> | null = null;
  #previewed = { samples: 0, at: 0, took: 0 };
  readonly #abort = () => this.cancel();

  constructor(engine: RenderSource, options: Render3dOptions) {
    this.#options = options;
    this.result = new Promise((resolve, reject) => {
      this.#resolve = resolve;
      this.#reject = reject;
    });
    // Whoever only listens to progress is not told of an unhandled rejection.
    this.result.catch(() => undefined);
    if (options.signal?.aborted) {
      this.cancel();
      return;
    }
    options.signal?.addEventListener("abort", this.#abort, { once: true });
    void this.#prepare(engine).catch((e: unknown) => this.#fail(asError(e)));
  }

  get progress(): Render3dProgress {
    const elapsedMs = this.#elapsed();
    const fraction = this.#total === 0 ? 0 : Math.min(1, this.#done / this.#total);
    const known = fraction > 0 && elapsedMs > 500 && this.#state !== "done";
    return {
      state: this.#state,
      fraction,
      prepared: this.#prepared(),
      samplesDone: this.#samplesDone,
      samples: this.#trace.samples,
      width: this.#trace.width,
      height: this.#trace.height,
      workers: [...this.#tracers].filter((t) => t.tile !== null).length,
      elapsedMs,
      remainingMs: known ? (elapsedMs * (1 - fraction)) / fraction : null,
    };
  }

  #prepared(): { done: number; total: number } {
    if (this.#asked === 0) return { done: 0, total: 0 };
    const total = 1 + 2 * (this.#asked + 1);
    if (this.#total > 0) return { done: total, total };
    let done = 1 + this.#filmSteps;
    for (const t of this.#tracers) done += Number(t.loaded) + Number(t.ready);
    return { done: Math.min(done, total), total };
  }

  onProgress(l: (p: Render3dProgress) => void): () => void {
    this.#progressListeners.add(l);
    return () => this.#progressListeners.delete(l);
  }

  onPreview(l: (p: Render3dPreview) => void): () => void {
    this.#previewListeners.add(l);
    return () => this.#previewListeners.delete(l);
  }

  pause(): void {
    if (this.#state !== "rendering") return;
    this.#clock(false);
    this.#set("paused");
  }

  resume(): void {
    if (this.#state !== "paused") return;
    this.#clock(true);
    this.#set("rendering");
    this.#feed();
  }

  stop(): void {
    if (this.#state === "rendering" || this.#state === "paused") this.#finish();
  }

  cancel(): void {
    this.#end("cancelled", new Render3dError("cancelled", "The render was cancelled."));
  }

  get #over(): boolean {
    return this.#state === "done" || this.#state === "failed" || this.#state === "cancelled";
  }

  async #prepare(engine: RenderSource): Promise<void> {
    const o = this.#options;
    const method: ExtMethod = "view3d.scene";
    const reply = await engine.ext(method, {
      hidden: o.hidden ?? true,
      ...(o.camera !== undefined && o.camera !== "" ? { camera: o.camera } : {}),
      // A vertical picture takes the middle of the view.
      ...(o.width !== undefined && o.height !== undefined && o.width > 0 && o.height > 0
        ? { shape: o.width / o.height }
        : {}),
    });
    if (this.#over) return;
    if (!reply.bytes) throw new Render3dError("crashed", "The engine sent no scene.");
    const file = reply.value;
    const samples = Math.round(o.samples ?? file.samples);
    if (!(samples >= 1 && samples <= MAX_SAMPLES))
      throw new Render3dError("bad-params", `The samples must be from 1 to ${MAX_SAMPLES}.`);
    this.#trace = {
      ...renderSize(o, file),
      samples,
      seed: Math.max(0, Math.round(o.seed ?? 1)) % 2 ** 32,
      fixedExposure: o.fixedExposure ?? false,
    };
    this.#camera = file.camera;
    this.#scene = reply.bytes;
    const n = Math.min(
      32,
      Math.max(1, Math.round(o.workers ?? defaultRenderWorkers(this.#scene.byteLength))),
    );
    this.#asked = n;
    this.#emit();
    this.#openFilm();
    for (let i = 0; i < n; i++) this.#openTracer();
    this.#timer = setInterval(() => this.#tick(), TICK_MS);
  }

  #worker(onMessage: (m: RenderWorkerMessage) => void, onCrash: (message: string) => void): Worker {
    const custom = this.#options.workerUrl;
    // The literal form, so bundlers emit the worker (see `client.ts`).
    const worker =
      this.#options.createWorker?.() ??
      (custom === undefined
        ? new Worker(new URL("./renderWorker.ts", import.meta.url), { type: "module", name: "bidcad-render" })
        : new Worker(custom, { type: "module", name: "bidcad-render" }));
    let dead = false;
    const crashed = (message: string) => {
      if (dead || this.#over) return;
      dead = true;
      worker.terminate();
      onCrash(message);
    };
    worker.onmessage = (e: MessageEvent<RenderWorkerMessage>) => {
      if (dead || this.#over) return;
      if (e.data.type === "crash") crashed(e.data.message);
      else if (e.data.type === "refused") this.#fail(refusal(e.data.message));
      else onMessage(e.data);
    };
    worker.onerror = (e) => {
      e.preventDefault();
      crashed(e.message || "The render worker could not be loaded.");
    };
    worker.onmessageerror = () => crashed("A message of a render worker could not be read.");
    return worker;
  }

  #open(worker: Worker, jobs: boolean): void {
    // Every worker gets a copy.
    const scene = this.#scene.slice(0);
    const wasmUrl = this.#options.wasmUrl;
    const message: RenderWorkerRequest = {
      type: "open",
      scene,
      options: this.#trace,
      jobs,
      ...(wasmUrl !== undefined ? { wasmUrl: String(wasmUrl) } : {}),
    };
    worker.postMessage(message, [scene]);
  }

  #openTracer(): void {
    const t: Tracer = {
      loaded: false,
      ready: false,
      tile: null,
      since: performance.now(),
      worker: this.#worker(
        (m) => {
          t.since = performance.now();
          if (m.type === "loaded") t.loaded = true;
          else if (m.type === "open") t.ready = true;
          else if (m.type === "tile") this.#arrived(t, m);
          if (this.#state === "preparing") this.#emit();
          this.#feed();
        },
        (message) => this.#lost(t, message),
      ),
    };
    this.#tracers.add(t);
    this.#open(t.worker, false);
  }

  #openFilm(): void {
    this.#filmSteps = 0;
    const film = this.#worker(
      (m) => {
        if (m.type === "loaded") {
          this.#filmSteps = 1;
          this.#emit();
        } else if (m.type === "open") this.#plan(m.jobs);
        else if (m.type === "preview") this.#showPreview(m);
        else if (m.type === "finish") {
          const { width, height } = this.#trace;
          const { samples, blob, image } = m;
          this.#samplesDone = samples;
          const elapsedMs = this.#elapsed();
          this.#resolve({ blob, image, width, height, samples, elapsedMs, camera: this.#camera });
          this.#end("done");
        }
      },
      (message) => {
        // The picture so far is gone: once more from the start.
        if (this.#filmRestarted) {
          this.#fail(new Render3dError("crashed", `The render stopped: ${message}`));
          return;
        }
        this.#filmRestarted = true;
        this.#filmBusy = false;
        this.#tiles = [];
        this.#todo = [];
        this.#openFilm();
      },
    );
    this.#film = film;
    this.#open(film, true);
  }

  /** The film is ready: its list of tiles is the work to do. */
  #plan(list: Uint32Array): void {
    const tiles: Tile[] = [];
    for (let i = 0; i + 6 <= list.length; i += 6) tiles.push([...list.subarray(i, i + 6)] as unknown as Tile);
    this.#tiles = tiles;
    this.#todo = tiles.map((_, i) => i).reverse();
    this.#done = 0;
    this.#samplesDone = 0;
    this.#total = tiles.reduce((n, t) => n + weight(t), 0);
    const passes = new Map<number, number>();
    for (const t of tiles) passes.set(t[5], (passes.get(t[5]) ?? 0) + 1);
    this.#passes = [...passes].sort((a, b) => a[0] - b[0]).map(([end, left]) => ({ end, left }));
    this.#previewed = { samples: 0, at: 0, took: 0 };
    if (this.#state === "preparing") {
      this.#clock(true);
      this.#set("rendering");
    } else if (this.#state === "finishing") {
      this.#clock(true);
      this.#set("rendering");
    }
    this.#feed();
  }

  /** Give idle workers something to do. */
  #feed(): void {
    if (this.#state !== "rendering") return;
    for (const t of this.#tracers) {
      if (!t.ready || t.tile !== null) continue;
      const next = this.#todo.pop();
      const job = next === undefined ? undefined : this.#tiles[next];
      if (next === undefined || job === undefined) break;
      t.tile = next;
      t.since = performance.now();
      const message: RenderWorkerRequest = { type: "tile", id: next, job };
      t.worker.postMessage(message);
    }
  }

  #arrived(t: Tracer, m: { id: number; part: ArrayBuffer }): void {
    const expected = t.tile === m.id;
    t.tile = null;
    const tile = this.#tiles[m.id];
    // Late: the render finishes, or started over (its tiles are asked for again).
    if (!expected || !tile || (this.#state !== "rendering" && this.#state !== "paused")) return;
    const merge: RenderWorkerRequest = { type: "merge", part: m.part };
    this.#film?.postMessage(merge, [m.part]);
    this.#done += weight(tile);
    const pass = this.#passes.find((p) => p.end === tile[5]);
    if (pass) pass.left -= 1;
    for (let p = this.#passes[0]; p !== undefined && p.left <= 0; p = this.#passes[0]) {
      this.#samplesDone = p.end;
      this.#passes.shift();
    }
    if (this.#passes.length === 0) this.#finish();
    else this.#preview();
  }

  #lost(t: Tracer, message: string): void {
    this.#tracers.delete(t);
    this.#lastCrash = message;
    if (t.tile !== null && this.#tiles[t.tile] !== undefined) {
      const n = (this.#failures.get(t.tile) ?? 0) + 1;
      this.#failures.set(t.tile, n);
      if (n >= 3) {
        this.#fail(new Render3dError("crashed", `The render stopped: ${message}`));
        return;
      }
      this.#todo.push(t.tile);
    }
    if (this.#state === "finishing") return;
    if (this.#restarts < MAX_RESTARTS) {
      this.#restarts += 1;
      this.#openTracer();
    } else if (this.#tracers.size === 0) {
      this.#fail(new Render3dError("crashed", `The render stopped: ${this.#lastCrash}`));
    }
  }

  #preview(): void {
    const side = this.#options.previewSize ?? 1600;
    if (this.#filmBusy || side <= 0 || this.#previewListeners.size === 0) return;
    const { samples, at, took } = this.#previewed;
    const wait = Math.max(this.#options.previewEveryMs ?? 700, took * 6);
    // Not before every pixel has something to show, and only when there is more to see.
    if (this.#samplesDone <= samples || performance.now() - at < wait) return;
    this.#filmBusy = true;
    this.#previewed = { samples: this.#samplesDone, at: performance.now(), took };
    const message: RenderWorkerRequest = { type: "preview", side };
    this.#film?.postMessage(message);
  }

  #showPreview(m: { samples: number; image: ImageBitmap | null }): void {
    this.#filmBusy = false;
    this.#previewed.took = performance.now() - this.#previewed.at;
    if (!m.image) return;
    const listeners = [...this.#previewListeners];
    if (listeners.length === 0 || this.#state === "finishing") m.image.close();
    else for (const l of listeners) quietly(() => l({ image: m.image as ImageBitmap, samples: m.samples }));
  }

  #finish(): void {
    if (this.#samplesDone === 0 && this.#done === 0 && this.#passes.length > 0) {
      this.cancel();
      return;
    }
    this.#clock(false);
    this.#set("finishing");
    for (const t of this.#tracers) t.worker.terminate();
    this.#tracers.clear();
    const message: RenderWorkerRequest = { type: "finish", denoise: this.#options.denoise ?? true };
    this.#film?.postMessage(message);
  }

  #tick(): void {
    const now = performance.now();
    for (const t of [...this.#tracers]) {
      if ((t.tile !== null || !t.ready) && now - t.since > STALLED_MS) {
        t.worker.terminate();
        this.#lost(t, "A render worker stopped answering.");
      }
    }
    if (this.#state === "rendering") {
      this.#preview();
      this.#emit();
    }
  }

  #elapsed(): number {
    return this.#active + (this.#startedAt === null ? 0 : performance.now() - this.#startedAt);
  }

  #clock(run: boolean): void {
    this.#active = this.#elapsed();
    this.#startedAt = run ? performance.now() : null;
  }

  #set(state: Render3dState): void {
    this.#state = state;
    this.#emit();
  }

  #emit(): void {
    if (this.#progressListeners.size === 0) return;
    const p = this.progress;
    for (const l of [...this.#progressListeners]) quietly(() => l(p));
  }

  #fail(e: Render3dError): void {
    this.#end("failed", e);
  }

  /** The end, one way or another: nothing is kept. */
  #end(state: "done" | "failed" | "cancelled", error?: Render3dError): void {
    if (this.#over) return;
    this.#clock(false);
    this.#options.signal?.removeEventListener("abort", this.#abort);
    if (this.#timer !== null) clearInterval(this.#timer);
    for (const t of this.#tracers) t.worker.terminate();
    this.#tracers.clear();
    this.#film?.terminate();
    this.#film = null;
    this.#scene = new ArrayBuffer(0);
    this.#tiles = [];
    this.#todo = [];
    if (error) this.#reject(error);
    this.#set(state);
    this.#progressListeners.clear();
    this.#previewListeners.clear();
  }
}

function weight(t: Tile): number {
  return t[2] * t[3] * (t[5] - t[4]);
}

function quietly(f: () => void): void {
  try {
    f();
  } catch {
    // A failing listener must not stop the render.
  }
}

function refusal(message: string): Render3dError {
  return new Render3dError(/triangles|pixels/.test(message) ? "too-large" : "bad-params", message);
}

function asError(e: unknown): Render3dError {
  if (e instanceof Render3dError) return e;
  if (e instanceof EngineError)
    return new Render3dError(e.code === "tooLarge" ? "too-large" : "bad-params", e.message);
  return new Render3dError("crashed", e instanceof Error ? e.message : String(e));
}
