// Realistic renders: the engine sends the scene once and one worker makes it ready for all; a pool of workers
// traces it in small tasks, and one more says which and gathers them into the picture. The page and the engine
// stay free; everything ends with the render.
import type { ExtMethod, Scene3dParams } from "@bidcad/protocol";
import { type Underway, underWay } from "./activity.ts";
import type { AsideFile } from "./aside.ts";
import type { EngineClient } from "./client.ts";
import { EngineError } from "./errors.ts";
import { learn, loading, newWorker, work } from "./renderSpeed.ts";

/** What the workers are told. `scene`: made ready, in memory of all where the page may have that. */
export type RenderWorkerRequest =
  | { type: "load"; module?: WebAssembly.Module; wasmUrl?: string }
  | { type: "prepare"; scene: ArrayBuffer; options: TraceOptions; shared: boolean }
  | { type: "open"; picture: boolean; scene: ArrayBufferLike; options: TraceOptions; grade?: string }
  | { type: "remember"; light: ArrayBuffer }
  /** Nothing is traced any more: the scene can go. */
  | { type: "forget" }
  | { type: "task"; id: number; task: ArrayBuffer }
  /** Bring task `index` of the last round, for the task `id`. */
  | { type: "bring"; index: number; id: number }
  | { type: "merge"; part: ArrayBuffer }
  /** Everything given out is merged: what is next? `last`: no more samples, whatever there is. */
  | { type: "next"; last: boolean }
  /** `samples`: those every pixel has by now, of so many. */
  | { type: "preview"; side: number; samples: number; of: number }
  /** Another grade (JSON) from now on. */
  | { type: "grade"; grade: string }
  | { type: "finish"; denoise: boolean; light: boolean }
  | { type: "measure"; ms: number }
  /** A small picture of one material, no scene needed. */
  | { type: "material"; id: number; material: string; shape: string; side: number; time: number };

export type RenderWorkerMessage =
  /** The path tracer is there; the first worker passes it on to the others. */
  | { type: "loaded"; module?: WebAssembly.Module }
  | { type: "preparing"; share: number }
  | { type: "prepared"; scene: ArrayBufferLike }
  | { type: "open" }
  | { type: "refused"; message: string }
  | {
      type: "round";
      tasks: RoundTask[];
      /** For every tracer to remember before it begins. */
      light: ArrayBuffer | null;
      /** The finished share of the work. */
      progress: number;
      /** All samples are taken: what is left only removes noise. */
      last: boolean;
      /** The tasks remove noise: from all of the picture, or from the part that is being made. */
      cleaning: boolean;
      /** Rows that have begun or are done, of a picture made in parts; else 0. */
      begun: number;
    }
  | { type: "brought"; id: number; task: ArrayBuffer }
  | { type: "part"; id: number; part: ArrayBuffer }
  | { type: "preview"; samples: number; image: ImageBitmap | null }
  | { type: "finish"; blob: Blob; image: ImageBitmap | null; light: ArrayBuffer | AsideFile | null }
  | { type: "speed"; paths: number; ms: number }
  | { type: "material"; id: number; image: ImageBitmap | null }
  | { type: "crash"; message: string };

export interface RoundTask {
  /** `null`: large, so it is brought when a worker is free. */
  task: ArrayBuffer | null;
  /** Its part of the whole work. */
  share: number;
  /** Samples every pixel has when it and all before it are done; 0: it prepares the picture. */
  brings: number;
}

export interface TraceOptions {
  width: number;
  height: number;
  samples: number;
  seed: number;
  fixedExposure: boolean;
  denoise: boolean;
  /** Rows of the picture that are held at once, about; 0: all of them. */
  held: number;
}

export interface Render3dOptions {
  /** A camera of the drawing, by name or handle. Default: what the 3D view shows (its active camera in 2D). */
  camera?: string;
  /** Without a camera: the view of an earlier picture (`Render3dResult.view`) instead of that of now. */
  view?: readonly number[];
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
  /** What is done with the finished light, as JSON (default: what the camera or the drawing has, `render.grade`). */
  grade?: string;
  /** Hand over the light of the picture as well, so that its colour can change later (`Darkroom`). */
  light?: boolean;
  /** Workers that trace (default `defaultRenderWorkers()`). */
  workers?: number;
  /** Longest side of the previews, pixels (default 1600; 0: none). */
  previewSize?: number;
  /** Shortest time between previews, ms (default 700). */
  previewEveryMs?: number;
  /** Bytes of memory of this computer (default: what the browser says). A larger picture is made in parts. */
  memory?: number;
  /** Stop the render, like `cancel()`. */
  signal?: AbortSignal;
  /** The worker module and the wasm (default: this package's). */
  workerUrl?: string | URL;
  wasmUrl?: string | URL;
  /** How a worker is made (tests). */
  createWorker?: () => Worker;
}

export type Render3dState =
  /** The engine makes the scene, and it is made ready for the workers. */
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
  /** How far preparing is, in hundredths. `total` is 0 while the engine makes the scene. */
  prepared: { done: number; total: number };
  /** Samples every pixel has, of `samples`: of the part that is being made, where there are parts. */
  samplesDone: number;
  samples: number;
  width: number;
  height: number;
  /** Rows that have begun or are done, when the picture is made in parts; 0: it is made in one piece. */
  rows: number;
  /** Workers tracing now. */
  workers: number;
  /** Time spent tracing (pauses do not count), and what is left at this pace (`null`: not known yet). */
  elapsedMs: number;
  remainingMs: number | null;
}

export interface Render3dPreview {
  /** The caller closes it (`image.close()`) when it is drawn. */
  image: ImageBitmap;
  /** Samples per pixel; 0 for the first one, a sketch. */
  samples: number;
}

export interface Render3dResult {
  /** The picture as a PNG file. */
  blob: Blob;
  /** The same to draw (`null`: made in parts, or larger than the browser's bitmaps). The caller closes it. */
  image: ImageBitmap | null;
  width: number;
  height: number;
  /** Samples every pixel has: fewer than asked for after `stop()`. */
  samples: number;
  elapsedMs: number;
  /** The camera's name (empty: the view's own). */
  camera: string;
  /** The view it was made from when that is no camera of the drawing; for `Render3dOptions.view`. */
  view: readonly number[] | null;
  /** What was done with its light, as JSON (empty: nothing). */
  grade: string;
  /**
   * Its light, when it was asked for: eight bytes a pixel. Of a picture made in parts it is on the disk, and
   * whoever takes it (`Darkroom.open`) answers for it.
   */
  light: ArrayBuffer | AsideFile | null;
}

/** What `view3d.scene` is asked for a picture. */
export function sceneQuery(o: Render3dOptions): Scene3dParams {
  const { camera, view, width, height } = o;
  return {
    hidden: o.hidden ?? true,
    ...(camera !== undefined && camera !== "" ? { camera } : view !== undefined ? { view: [...view] } : {}),
    // A vertical picture takes the middle of the view.
    ...(width !== undefined && height !== undefined && width > 0 && height > 0
      ? { shape: width / height }
      : {}),
  };
}

export type Render3dErrorCode =
  /** `cancel()`, or the signal. */
  | "cancelled"
  /** A side is longer than any picture may be, or the scene needs more memory than there is. */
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
  /** What is being traced is finished; nothing new starts. */
  pause(): void;
  resume(): void;
  /** Finish with the samples there are, or with the first of every pixel. */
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
/** Pixels of one part of a picture made in parts: more of them make it no faster. */
const PART_PIXELS = 6e6;
/** Memory of a worker: per byte of the scene sent, and the rest. */
const SCENE_FACTOR = 1.6;
const WORKER_BYTES = 24e6;
const MAX_WORKERS = 8;
/** Restarts of workers before the render goes on with fewer. */
const MAX_RESTARTS = 4;
/** Of preparing, how much is making the scene ready; the rest is the workers taking it. */
const PREPARING = 0.85;
/** A worker this long silent over one task is dead, ms. */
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
  const fit = Math.floor(memory / 4 / (sceneBytes * SCENE_FACTOR + WORKER_BYTES));
  return Math.max(1, Math.min(n - 2, small, fit, MAX_WORKERS));
}

/** Pixels of the largest picture that is made in one piece here. */
export const inOnePiece = (memory = deviceMemory()): number =>
  Math.floor(Math.min(MAX_PICTURE_BYTES, memory / 2) / PIXEL_BYTES);

/**
 * How many rows of a picture are held at once: 0 for all of them. A larger one than fits is made in parts, which
 * takes longer and gives the same picture bit for bit.
 */
export function heldRows(size: { width: number; height: number }, memory = deviceMemory()): number {
  const most = inOnePiece(memory);
  if (size.width * size.height <= most) return 0;
  return Math.max(1, Math.floor(Math.min(PART_PIXELS, most / 2) / size.width));
}

/** The size to render, or why not. */
export function renderSize(
  options: Pick<Render3dOptions, "width" | "height">,
  own: { width: number; height: number },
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
  if (width > MAX_SIDE || height > MAX_SIDE)
    throw new Render3dError(
      "too-large",
      `A picture is at most ${MAX_SIDE} pixels wide and tall, not ${width} x ${height}.`,
    );
  return { width, height };
}

/** A picture that the processor makes. */
export interface ProcessorJob extends RenderJob {
  /** What is done with the light from now on, as JSON: the picture on its way goes on. */
  setGrade(grade: string): void;
}

interface Task extends RoundTask {
  id: number;
  /** Its place in the round. */
  index: number;
  /** Times a worker was lost over it. */
  failures: number;
}

interface Tracer {
  worker: Worker;
  ready: boolean;
  /** What it works on, and since when. */
  task: Task | null;
  since: number;
}

/** The path tracer of the last render. */
let compiled: { url: string; module: WebAssembly.Module | undefined } | null = null;

/** Start a realistic render of the 3D model. */
export function render3d(engine: RenderSource, options: Render3dOptions = {}): ProcessorJob {
  return new Job(engine, options);
}

class Job implements ProcessorJob {
  readonly result: Promise<Render3dResult>;
  #options: Render3dOptions;
  readonly #progressListeners = new Set<(p: Render3dProgress) => void>();
  readonly #previewListeners = new Set<(p: Render3dPreview) => void>();
  #resolve: (r: Render3dResult) => void = () => undefined;
  #reject: (e: Render3dError) => void = () => undefined;
  #state: Render3dState = "preparing";

  /** The scene made ready, once it is. */
  #scene: ArrayBufferLike | null = null;
  #module: WebAssembly.Module | undefined;
  #triangles = 0;
  #camera = "";
  #view: readonly number[] | null = null;
  #grade = "";
  #trace: TraceOptions = {
    width: 0,
    height: 0,
    samples: 0,
    seed: 1,
    fixedExposure: false,
    denoise: true,
    held: 0,
  };
  readonly #work: Underway = underWay("picture");
  #builder: Worker | null = null;
  #tracers = new Set<Tracer>();
  #film: Worker | null = null;
  #filmReady = false;
  #filmBusy = false;
  #filmRestarted = false;
  /** Workers asked for, and how far the scene is, 0 to 1. */
  #asked = 0;
  #built = 0;
  #restarts = 0;
  #lastCrash = "";

  /** The round: tasks to do, the next one last; those not merged yet, and its passes over the picture. */
  #todo: Task[] = [];
  #left = 0;
  #passes: { end: number; left: number }[] = [];
  #serial = 0;
  #light: ArrayBuffer | null = null;
  /** The finished share of the work. */
  #done = 0;
  /** There is a sketch to show; samples every pixel (of the part) has. */
  #sketched = false;
  /** In parts: when the first got its samples. The sketch before is done sooner than its share says. */
  #since: { at: number; done: number } | null = null;
  #samplesDone = 0;
  /** In parts: rows begun, and the fewest samples a pixel of the parts before has. */
  #begun = 0;
  #fewest = Number.POSITIVE_INFINITY;
  /** The round removes noise. */
  #cleaning = false;
  #stopping = false;
  /** The film was asked what is next. */
  #asking = false;

  #active = 0;
  #finishingAt = 0;
  #startedAt: number | null = null;
  #timer: ReturnType<typeof setInterval> | null = null;
  #previewed = { samples: -1, at: 0, took: 0 };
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
    const fraction = Math.min(1, this.#done);
    // In parts nobody knows it before the first of them is under way.
    const parts = this.#trace.held > 0;
    const { at, done } = this.#since ?? { at: 0, done: parts ? 1 : 0 };
    const known = fraction - done > (parts ? 0.01 : 0) && elapsedMs > 500 && this.#state !== "done";
    return {
      state: this.#state,
      fraction,
      prepared: this.#prepared(),
      samplesDone: this.#samplesDone,
      samples: this.#trace.samples,
      width: this.#trace.width,
      height: this.#trace.height,
      rows: this.#begun,
      workers: [...this.#tracers].filter((t) => t.task !== null).length,
      elapsedMs,
      remainingMs: known ? ((elapsedMs - at) * (1 - fraction)) / (fraction - done) : null,
    };
  }

  #prepared(): { done: number; total: number } {
    if (this.#asked === 0) return { done: 0, total: 0 };
    if (this.#state !== "preparing") return { done: 100, total: 100 };
    const ready = Number(this.#filmReady) + [...this.#tracers].filter((t) => t.ready).length;
    const share = PREPARING * this.#built + ((1 - PREPARING) * ready) / (this.#asked + 1);
    return { done: Math.min(99, Math.round(100 * share)), total: 100 };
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
    if (this.#state !== "rendering" && this.#state !== "paused") return;
    // A picture with holes is none: the first sample of every pixel is taken yet.
    this.#stopping = true;
    this.resume();
    this.#halt();
  }

  setGrade(grade: string): void {
    this.#options = { ...this.#options, grade };
    this.#grade = grade;
    const message: RenderWorkerRequest = { type: "grade", grade };
    if (!this.#over && this.#filmReady) this.#film?.postMessage(message);
    // The next preview shows it, whether there are more samples or not.
    this.#previewed.samples = -1;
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
    const reply = await engine.ext(method, sceneQuery(o));
    if (this.#over) return;
    if (!reply.bytes) throw new Render3dError("crashed", "The engine sent no scene.");
    const file = reply.value;
    const samples = Math.round(o.samples ?? file.samples);
    if (!(samples >= 1 && samples <= MAX_SAMPLES))
      throw new Render3dError("bad-params", `The samples must be from 1 to ${MAX_SAMPLES}.`);
    const size = renderSize(o, file);
    this.#trace = {
      ...size,
      held: heldRows(size, o.memory),
      samples,
      seed: Math.max(0, Math.round(o.seed ?? 1)) % 2 ** 32,
      fixedExposure: o.fixedExposure ?? false,
      denoise: o.denoise ?? true,
    };
    this.#camera = file.camera;
    this.#view = file.view ?? null;
    this.#grade = o.grade ?? file.grade;
    this.#triangles = file.triangles;
    const n = o.workers ?? defaultRenderWorkers(reply.bytes.byteLength);
    this.#asked = Math.min(32, Math.max(1, Math.round(n)));
    this.#emit();
    this.#build(reply.bytes);
    this.#timer = setInterval(() => this.#tick(), TICK_MS);
  }

  /** One worker makes the scene ready while the others start. */
  #build(scene: ArrayBuffer): void {
    const from = performance.now();
    const builder = this.#worker(
      (m) => {
        if (m.type === "loaded") {
          // (Kept for the next render: by then the browser has made it fast.)
          this.#module = m.module ?? this.#module;
          compiled = { url: String(this.#options.wasmUrl ?? ""), module: this.#module };
          this.#openFilm();
          for (let i = 0; i < this.#asked; i++) this.#openTracer();
        } else if (m.type === "preparing") this.#built = m.share;
        else if (m.type === "prepared") {
          this.#built = 1;
          learn({ building: (performance.now() - from) / Math.max(1, this.#triangles) });
          builder.terminate();
          this.#builder = null;
          this.#scene = m.scene;
          if (this.#film) this.#open(this.#film, true);
          for (const t of this.#tracers) this.#open(t.worker, false);
        }
        this.#emit();
      },
      (message) => this.#fail(new Render3dError("crashed", `The render stopped: ${message}`)),
    );
    this.#builder = builder;
    if (compiled?.url === String(this.#options.wasmUrl ?? "")) this.#module = compiled.module;
    builder.postMessage(loading(this.#options.wasmUrl, this.#module));
    const shared = globalThis.crossOriginIsolated === true && typeof SharedArrayBuffer === "function";
    const message: RenderWorkerRequest = { type: "prepare", scene, options: this.#trace, shared };
    builder.postMessage(message, [scene]);
  }

  #worker(onMessage: (m: RenderWorkerMessage) => void, onCrash: (message: string) => void): Worker {
    const worker = newWorker(this.#options);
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

  /** Give a worker the scene, if it is ready; else it gets it when it is. */
  #open(worker: Worker, picture: boolean): void {
    if (this.#scene === null) return;
    const message: RenderWorkerRequest = {
      type: "open",
      picture,
      scene: this.#scene,
      options: this.#trace,
      ...(picture && this.#options.grade !== undefined ? { grade: this.#grade } : {}),
    };
    worker.postMessage(message);
  }

  #openTracer(): void {
    const t: Tracer = {
      ready: false,
      task: null,
      since: performance.now(),
      worker: this.#worker(
        (m) => {
          t.since = performance.now();
          if (m.type === "open") {
            t.ready = true;
            if (this.#light) this.#remember(t, this.#light);
          } else if (m.type === "part") this.#arrived(t, m);
          if (this.#state === "preparing") this.#emit();
          this.#feed();
        },
        (message) => this.#lost(t, message),
      ),
    };
    this.#tracers.add(t);
    t.worker.postMessage(loading(this.#options.wasmUrl, this.#module));
    this.#open(t.worker, false);
  }

  #remember(t: Tracer, light: ArrayBuffer): void {
    const message: RenderWorkerRequest = { type: "remember", light };
    t.worker.postMessage(message);
  }

  #openFilm(): void {
    this.#filmReady = false;
    const film = this.#worker(
      (m) => {
        if (m.type === "open") {
          this.#filmReady = true;
          this.#emit();
          this.#next();
        } else if (m.type === "round") this.#plan(m);
        else if (m.type === "brought") this.#brought(m);
        else if (m.type === "preview") this.#showPreview(m);
        else if (m.type === "finish") {
          const { width, height } = this.#trace;
          const { blob, image, light } = m;
          const samples = Math.min(this.#samplesDone, this.#fewest);
          const elapsedMs = this.#elapsed();
          if (this.#trace.held === 0)
            learn({ finishing: (performance.now() - this.#finishingAt) / (width * height) });
          const [camera, view, grade] = [this.#camera, this.#view, this.#grade];
          this.#resolve({ blob, image, width, height, samples, elapsedMs, camera, view, grade, light });
          this.#end("done");
        }
      },
      (message) => {
        // The picture so far is gone: once more from the start.
        if (this.#filmRestarted || this.#state === "finishing") {
          this.#fail(new Render3dError("crashed", `The render stopped: ${message}`));
          return;
        }
        this.#filmRestarted = true;
        this.#filmBusy = false;
        this.#asking = false;
        this.#todo = [];
        this.#left = 0;
        this.#passes = [];
        this.#light = null;
        this.#sketched = false;
        this.#since = null;
        this.#samplesDone = 0;
        this.#fewest = Number.POSITIVE_INFINITY;
        this.#begun = 0;
        this.#cleaning = false;
        this.#done = 0;
        for (const t of this.#tracers) t.task = null;
        this.#previewed = { samples: -1, at: 0, took: 0 };
        this.#openFilm();
      },
    );
    this.#film = film;
    film.postMessage(loading(this.#options.wasmUrl, this.#module));
    this.#open(film, true);
  }

  #next(last = false): void {
    this.#asking = true;
    const message: RenderWorkerRequest = { type: "next", last };
    this.#film?.postMessage(message);
  }

  /** What there is to do now. */
  #plan(m: Extract<RenderWorkerMessage, { type: "round" }>): void {
    this.#asking = false;
    this.#done = Math.max(this.#done, m.progress);
    this.#cleaning = m.cleaning;
    // (Where a picture is clean already, a round brings fewer samples than were asked for.)
    if ((m.cleaning || m.last) && !this.#stopping) this.#samplesDone = this.#trace.samples;
    if (m.begun !== this.#begun) {
      // The next part.
      if (this.#begun > 0) {
        this.#fewest = Math.min(this.#fewest, this.#stopping ? this.#samplesDone : this.#trace.samples);
        this.#samplesDone = 0;
      }
      this.#begun = m.begun;
    }
    if (m.last) {
      this.#finishing();
    } else if (this.#state !== "rendering" && this.#state !== "paused") {
      this.#clock(true);
      this.#set("rendering");
    }
    if (m.light) {
      this.#light = m.light;
      for (const t of this.#tracers) if (t.ready) this.#remember(t, m.light);
    }
    if (this.#trace.held > 0 && m.tasks.some((t) => t.brings > 0))
      this.#since ??= { at: this.#elapsed(), done: this.#done };
    this.#todo = m.tasks.map((t, index) => ({ ...t, id: ++this.#serial, index, failures: 0 })).reverse();
    this.#left = m.tasks.length;
    this.#work.plan(m.tasks.length);
    const passes = new Map<number, number>();
    for (const { brings } of m.tasks) if (brings > 0) passes.set(brings, (passes.get(brings) ?? 0) + 1);
    this.#passes = [...passes].sort((a, b) => a[0] - b[0]).map(([end, left]) => ({ end, left }));
    if (this.#left === 0 && m.last) this.#write();
    else if (this.#stopping && !m.last) this.#halt();
    this.#feed();
  }

  /** Give idle workers something to do. */
  #feed(): void {
    if (this.#state !== "rendering" && this.#state !== "finishing") return;
    for (const t of this.#tracers) {
      if (!t.ready || t.task !== null) continue;
      const task = this.#todo.pop();
      if (task === undefined) break;
      t.task = task;
      t.since = performance.now();
      if (task.task === null) {
        const bring: RenderWorkerRequest = { type: "bring", index: task.index, id: task.id };
        this.#film?.postMessage(bring);
        continue;
      }
      // A copy, so that another worker can do it if this one is lost.
      const message: RenderWorkerRequest = { type: "task", id: task.id, task: task.task };
      t.worker.postMessage(message);
    }
    if (this.#state !== "finishing" || this.#todo.length > 0) return;
    // Nothing is left for these: their memory serves the picture.
    for (const t of this.#tracers) {
      if (t.task !== null) continue;
      t.worker.terminate();
      this.#tracers.delete(t);
    }
  }

  /** A large task goes to the worker that waits for it, if it is still there. */
  #brought(m: { id: number; task: ArrayBuffer }): void {
    const t = [...this.#tracers].find((t) => t.task?.id === m.id);
    const message: RenderWorkerRequest = { type: "task", id: m.id, task: m.task };
    t?.worker.postMessage(message, [m.task]);
  }

  #arrived(t: Tracer, m: { id: number; part: ArrayBuffer }): void {
    const task = t.task;
    // Late: the picture was started over, and the worker has something else to do.
    if (task?.id !== m.id) return;
    t.task = null;
    const merge: RenderWorkerRequest = { type: "merge", part: m.part };
    this.#film?.postMessage(merge, [m.part]);
    this.#done += task.share;
    this.#left -= 1;
    this.#work.step();
    const pass = this.#passes.find((p) => p.end === task.brings);
    if (pass) pass.left -= 1;
    for (let p = this.#passes[0]; p !== undefined && p.left <= 0; p = this.#passes[0]) {
      this.#samplesDone = p.end;
      this.#passes.shift();
    }
    this.#merged();
  }

  /** One task less: what now? */
  #merged(): void {
    if (this.#state === "finishing") {
      if (this.#left === 0) this.#write();
      return;
    }
    this.#sketched ||= this.#left === 0;
    if (this.#stopping) this.#halt();
    else if (this.#left === 0) this.#next();
    this.#preview();
  }

  /** Stopped: go on when every pixel has something, with what is given out already. */
  #halt(): void {
    if (this.#asking) return;
    if (this.#cleaning) {
      if (this.#left === 0) this.#next();
      return;
    }
    if (this.#samplesDone > 0) {
      this.#left -= this.#todo.length;
      this.#todo = [];
    }
    if (this.#left === 0) this.#next(this.#samplesDone > 0);
  }

  #lost(t: Tracer, message: string): void {
    this.#tracers.delete(t);
    this.#lastCrash = message;
    if (this.#state === "finishing") {
      // Its part of the noise is left to the worker with the picture, and all of it when nobody is left.
      if (this.#tracers.size === 0) this.#left = 0;
      else if (t.task !== null) this.#left -= 1;
      else return;
      this.#merged();
      return;
    }
    if (t.task !== null) {
      t.task.failures += 1;
      if (t.task.failures >= 3) {
        this.#fail(new Render3dError("crashed", `The render stopped: ${message}`));
        return;
      }
      this.#todo.push(t.task);
    }
    if (this.#restarts < MAX_RESTARTS) {
      this.#restarts += 1;
      this.#openTracer();
    } else if (this.#tracers.size === 0) {
      this.#fail(new Render3dError("crashed", `The render stopped: ${this.#lastCrash}`));
      return;
    }
    this.#feed();
  }

  #preview(): void {
    const side = this.#options.previewSize ?? 1600;
    if (this.#filmBusy || side <= 0 || this.#previewListeners.size === 0) return;
    const { samples, at, took } = this.#previewed;
    const wait = Math.max(this.#options.previewEveryMs ?? 700, took * 6);
    // A sketch first, then only when there is more to see (of a picture in parts there is all the time).
    if (this.#samplesDone === 0 && !this.#sketched) return;
    const more = this.#trace.held > 0 || this.#samplesDone > samples;
    if (!more || performance.now() - at < wait) return;
    this.#filmBusy = true;
    this.#previewed = { samples: this.#samplesDone, at: performance.now(), took };
    const message: RenderWorkerRequest = {
      type: "preview",
      side,
      samples: this.#samplesDone,
      of: this.#trace.samples,
    };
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

  /** Nothing is traced any more. */
  #finishing(): void {
    if (this.#state === "finishing") return;
    this.#clock(false);
    this.#finishingAt = performance.now();
    this.#scene = null;
    const forget: RenderWorkerRequest = { type: "forget" };
    for (const t of this.#tracers) t.worker.postMessage(forget);
    const { width, height, samples } = this.#trace;
    const taken = work(width * height, samples) * Math.min(1, this.#done);
    // (Nothing to learn from what is over at once.)
    if (this.#elapsed() > 300 && taken > 0)
      learn({ tracing: (this.#elapsed() * this.#tracers.size) / taken });
    this.#set("finishing");
  }

  /** The noise is gone: the file. */
  #write(): void {
    for (const t of this.#tracers) t.worker.terminate();
    this.#tracers.clear();
    const message: RenderWorkerRequest = {
      type: "finish",
      denoise: this.#trace.denoise,
      light: this.#options.light === true,
    };
    this.#film?.postMessage(message);
  }

  #tick(): void {
    const now = performance.now();
    for (const t of [...this.#tracers]) {
      if ((t.task !== null || (!t.ready && this.#scene !== null)) && now - t.since > STALLED_MS) {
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
    this.#work.end();
    this.#options.signal?.removeEventListener("abort", this.#abort);
    if (this.#timer !== null) clearInterval(this.#timer);
    for (const t of this.#tracers) t.worker.terminate();
    this.#tracers.clear();
    this.#builder?.terminate();
    this.#builder = null;
    this.#film?.terminate();
    this.#film = null;
    this.#scene = null;
    this.#light = null;
    this.#module = undefined;
    this.#todo = [];
    if (error) this.#reject(error);
    this.#set(state);
    this.#progressListeners.clear();
    this.#previewListeners.clear();
  }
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
