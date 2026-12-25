// Realistic pictures on the fastest device there is: the graphics card when it can, the processor's workers
// (`render3d.ts`) when it cannot, and the caller is told which and why.
import { type Underway, underWay } from "../activity.ts";
import {
  Render3dError,
  type Render3dOptions,
  type Render3dPreview,
  type Render3dProgress,
  type Render3dResult,
  type Render3dState,
  type RenderJob,
  type RenderSource,
  render3d,
  renderSize,
  sceneQuery,
} from "../render3d.ts";
import {
  CardCancelled,
  type CardPicture,
  CardRefused,
  CardStage,
  type CardStageOptions,
  type CardTask,
} from "./stage.ts";

/** Where a picture is made. */
export type RenderDevice =
  | { on: "card"; card: string }
  /** `why`: in words for the user; empty when it was asked for. */
  | { on: "processor"; why: string };

export interface PictureOptions extends Render3dOptions {
  /** `auto` (default): the card, and the processor when that fails. */
  device?: "auto" | "card" | "processor";
  /** Samples when the processor makes it, if not the same: it is much slower. */
  processorSamples?: number;
  /** The card's worker (tests, other places of the files). */
  card?: CardStageOptions;
  /** Keeps the scene on the card for the next picture. Without it the card is given back at once. */
  keep?: CardShelf;
}

export interface PictureJob extends RenderJob {
  /** `null` until it is known; it changes when the card gives up half way. */
  readonly device: RenderDevice | null;
  onDevice(l: (d: RenderDevice) => void): () => void;
}

const MAX_SAMPLES = 65_536;

/** How long the card holds a scene that no picture is made of: its memory is small, and others want it. */
export const CARD_IDLE_MS = 3 * 60_000;

/**
 * The scene on the card between pictures, so that only the first one of it waits for it to get there. It holds
 * one scene at most, lends it to one picture at a time, and gives the card back after a while without any, or
 * when told to.
 */
export class CardShelf {
  readonly #idleMs: number;
  /** The one nobody is using. */
  #stage: CardStage | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  /** Settles when the stage lent last is given back. */
  #free: Promise<void> = Promise.resolve();
  #drops = 0;
  readonly #wanted = new Set<() => void>();
  #busy = false;
  readonly #lent = new WeakMap<CardStage, { drops: number; free: () => void }>();

  constructor(idleMs = CARD_IDLE_MS) {
    this.#idleMs = idleMs;
  }

  /**
   * The card with `scene` on it, to be given back with `give`. Rejects as `CardStage.open` does. A scene that
   * differs from the one kept in its cameras only is not packed again. `tracks`: see `CardStage.load`.
   */
  async take(scene: ArrayBuffer, options: CardStageOptions = {}, tracks = ""): Promise<CardStage> {
    const before = this.#free;
    if (this.#busy) for (const l of [...this.#wanted]) l();
    this.#busy = true;
    let free: () => void = () => undefined;
    this.#free = new Promise((resolve) => {
      free = () => {
        if (this.#free === mine) this.#busy = false;
        resolve();
      };
    });
    const mine = this.#free;
    await before;
    const drops = this.#drops;
    let stage = this.#unshelve();
    try {
      if (stage?.alive) await stage.load(scene, tracks);
      else stage = await CardStage.open(scene, options, tracks);
    } catch (e) {
      free();
      throw e;
    }
    this.#lent.set(stage, { drops, free });
    return stage;
  }

  /** Somebody asks for the stage while it is lent: who can do without it for a while should give it back. */
  onWanted(l: () => void): () => void {
    this.#wanted.add(l);
    return () => this.#wanted.delete(l);
  }

  /** Settles when the stage is not lent. */
  async free(): Promise<void> {
    for (let f = this.#free; ; f = this.#free) {
      await f;
      if (f === this.#free) return;
    }
  }

  /** A picture is done with the stage. */
  give(stage: CardStage): void {
    const lent = this.#lent.get(stage);
    if (!lent) return;
    this.#lent.delete(stage);
    // Dropped while it was lent: it is not kept.
    if (lent.drops !== this.#drops) stage.close();
    else if (stage.alive) {
      this.#stage = stage;
      this.#timer = setTimeout(() => this.drop(), this.#idleMs);
    }
    lent.free();
  }

  /** Give the card back: now, or when the picture that has the stage is done with it. */
  drop(): void {
    this.#drops += 1;
    this.#unshelve()?.close();
  }

  #unshelve(): CardStage | null {
    if (this.#timer !== null) clearTimeout(this.#timer);
    this.#timer = null;
    const stage = this.#stage;
    this.#stage = null;
    return stage;
  }
}

/** Start a realistic render of the 3D model: as `render3d`, on the graphics card when there is one. */
export function renderPicture(engine: RenderSource, options: PictureOptions = {}): PictureJob {
  return new Job(engine, options);
}

class Job implements PictureJob {
  readonly result: Promise<Render3dResult>;
  readonly #engine: RenderSource;
  readonly #options: PictureOptions;
  readonly #progressListeners = new Set<(p: Render3dProgress) => void>();
  readonly #previewListeners = new Set<(p: Render3dPreview) => void>();
  readonly #deviceListeners = new Set<(d: RenderDevice) => void>();
  #resolve: (r: Render3dResult) => void = () => undefined;
  #reject: (e: Error) => void = () => undefined;
  #device: RenderDevice | null = null;
  #state: Render3dState = "preparing";
  #stage: CardStage | null = null;
  #task: CardTask<CardPicture> | null = null;
  /** The scene, for the processor when the card gives up: the drawing may be closed or changed by then. */
  #scene: RenderSource | null = null;
  readonly #work: Underway = underWay("picture");
  /** The processor's render, once it is its turn. */
  #other: RenderJob | null = null;
  #size = { width: 0, height: 0 };
  /** Two steps: the engine makes the scene, the card takes it. */
  #prepared = { done: 0, total: 0 };
  #samples = 0;
  #done = 0;
  #fraction = 0;
  #active = 0;
  #startedAt: number | null = null;
  readonly #abort = () => this.cancel();

  constructor(engine: RenderSource, options: PictureOptions) {
    this.#engine = engine;
    this.#options = options;
    this.result = new Promise((resolve, reject) => {
      this.#resolve = resolve;
      this.#reject = reject;
    });
    this.result.catch(() => undefined);
    if (options.signal?.aborted) {
      this.cancel();
      return;
    }
    if (options.device === "processor") {
      this.#onProcessor("");
      return;
    }
    options.signal?.addEventListener("abort", this.#abort, { once: true });
    void this.#onCard().catch((e: unknown) => this.#gaveUp(e));
  }

  get device(): RenderDevice | null {
    return this.#device;
  }

  get progress(): Render3dProgress {
    if (this.#other) return this.#other.progress;
    const elapsedMs = this.#elapsed();
    const known = this.#fraction > 0 && elapsedMs > 500 && !this.#over;
    return {
      state: this.#state,
      fraction: this.#fraction,
      prepared: this.#prepared,
      samplesDone: this.#done,
      samples: this.#samples,
      ...this.#size,
      rows: 0,
      workers: this.#state === "rendering" ? 1 : 0,
      elapsedMs,
      remainingMs: known ? (elapsedMs * (1 - this.#fraction)) / this.#fraction : null,
    };
  }

  onProgress(l: (p: Render3dProgress) => void): () => void {
    this.#progressListeners.add(l);
    const off = this.#other?.onProgress(l);
    return () => {
      this.#progressListeners.delete(l);
      off?.();
    };
  }

  onPreview(l: (p: Render3dPreview) => void): () => void {
    this.#previewListeners.add(l);
    const off = this.#other?.onPreview(l);
    return () => {
      this.#previewListeners.delete(l);
      off?.();
    };
  }

  onDevice(l: (d: RenderDevice) => void): () => void {
    this.#deviceListeners.add(l);
    if (this.#device) l(this.#device);
    return () => this.#deviceListeners.delete(l);
  }

  pause(): void {
    this.#other?.pause();
    if (this.#other || this.#state !== "rendering") return;
    this.#task?.pause();
    this.#clock(false);
    this.#set("paused");
  }

  resume(): void {
    this.#other?.resume();
    if (this.#other || this.#state !== "paused") return;
    this.#task?.resume();
    this.#clock(true);
    this.#set("rendering");
  }

  stop(): void {
    this.#other?.stop();
    if (this.#state === "paused") this.resume();
    if (!this.#other && this.#state === "rendering") this.#task?.stop();
  }

  cancel(): void {
    if (this.#other) this.#other.cancel();
    else this.#end("cancelled", new Render3dError("cancelled", "The render was cancelled."));
  }

  get #over(): boolean {
    return this.#state === "done" || this.#state === "failed" || this.#state === "cancelled";
  }

  async #onCard(): Promise<void> {
    const o = this.#options;
    const reply = await this.#engine.ext("view3d.scene", sceneQuery(o));
    if (this.#over) return;
    if (!reply.bytes) throw new Render3dError("crashed", "The engine sent no scene.");
    const file = reply.value;
    const samples = Math.round(o.samples ?? file.samples);
    if (!(samples >= 1 && samples <= MAX_SAMPLES))
      throw new Render3dError("bad-params", `The samples must be from 1 to ${MAX_SAMPLES}.`);
    this.#samples = samples;
    const grade = o.grade ?? file.grade;
    this.#size = renderSize(o, file);
    const copy = new Blob([reply.bytes]);
    this.#scene = {
      ext: (async () => ({ ...reply, bytes: await copy.arrayBuffer() })) as RenderSource["ext"],
    };
    this.#prepared = { done: 1, total: 2 };
    this.#emit();
    const stage = o.keep ? await o.keep.take(reply.bytes, o.card) : await CardStage.open(reply.bytes, o.card);
    if (this.#over) {
      this.#release(stage);
      return;
    }
    this.#stage = stage;
    this.#prepared = { done: 2, total: 2 };
    this.#set("rendering", { on: "card", card: stage.card });
    this.#clock(true);
    this.#task = stage.picture(
      {
        camera: "active",
        ...this.#size,
        samples,
        seed: Math.max(0, Math.round(o.seed ?? 1)) % 2 ** 32,
        denoise: o.denoise ?? true,
        fixedExposure: o.fixedExposure ?? false,
        grade,
      },
      {
        previewSize: o.previewSize ?? 1600,
        previewEveryMs: o.previewEveryMs ?? 700,
        ...(o.light ? { light: true } : {}),
        onProgress: (fraction, n) => {
          if (fraction > this.#fraction) this.#work.step();
          this.#fraction = Math.max(this.#fraction, fraction);
          if (n !== null) this.#done = n;
          if (this.#state === "rendering" && fraction >= 1) this.#set("finishing");
          else this.#emit();
        },
        onPreview: (image, n) => {
          const to = [...this.#previewListeners];
          if (to.length === 0) image.close();
          for (const l of to) quietly(() => l({ image, samples: n }));
        },
      },
    );
    const { blob, image, samples: got, light } = await this.#task.result;
    this.#task = null;
    if (this.#over) {
      image.close();
      return;
    }
    this.#clock(false);
    this.#done = got;
    this.#fraction = 1;
    const { camera, view = null } = file;
    this.#resolve({
      blob,
      image,
      ...this.#size,
      samples: got,
      elapsedMs: this.#active,
      camera,
      view,
      grade,
      light,
    });
    this.#end("done");
  }

  /** The card or the scene said no. */
  #gaveUp(e: unknown): void {
    if (this.#over) return;
    const text = e instanceof Error ? e.message : String(e);
    // What is wrong with the request or the engine is wrong on the processor, too: it says so in its words.
    const theirs = e instanceof CardRefused || e instanceof Render3dError;
    if (e instanceof CardCancelled) this.cancel();
    else if (theirs && !(e instanceof CardRefused)) this.#end("failed", e as Error);
    else if (this.#options.device === "card") this.#end("failed", new Render3dError("crashed", text));
    else this.#onProcessor(text);
  }

  #onProcessor(why: string): void {
    this.#leave();
    this.#clock(false);
    this.#work.end();
    const { device: _, card: __, keep: ___, processorSamples: samples, ...options } = this.#options;
    const job = render3d(
      this.#scene ?? this.#engine,
      samples === undefined ? options : { ...options, samples },
    );
    this.#other = job;
    for (const l of this.#progressListeners) job.onProgress(l);
    for (const l of this.#previewListeners) job.onPreview(l);
    this.#tell({ on: "processor", why });
    job.result.then(this.#resolve, this.#reject);
  }

  #leave(): void {
    this.#options.signal?.removeEventListener("abort", this.#abort);
    if (this.#stage) this.#release(this.#stage);
    this.#stage = null;
    this.#task = null;
  }

  /** Done with the card: it is given back, or keeps the scene for the next picture. */
  #release(stage: CardStage): void {
    const shelf = this.#options.keep;
    if (!shelf) {
      stage.close();
      return;
    }
    // A picture still being made of it must end first.
    this.#task?.cancel();
    shelf.give(stage);
  }

  #elapsed(): number {
    return this.#active + (this.#startedAt === null ? 0 : performance.now() - this.#startedAt);
  }

  #clock(run: boolean): void {
    this.#active = this.#elapsed();
    this.#startedAt = run ? performance.now() : null;
  }

  #tell(d: RenderDevice): void {
    this.#device = d;
    for (const l of [...this.#deviceListeners]) quietly(() => l(d));
  }

  #set(state: Render3dState, device?: RenderDevice): void {
    this.#state = state;
    if (device) this.#tell(device);
    this.#emit();
  }

  #emit(): void {
    const p = this.progress;
    for (const l of [...this.#progressListeners]) quietly(() => l(p));
  }

  #end(state: "done" | "failed" | "cancelled", error?: Error): void {
    if (this.#over) return;
    this.#clock(false);
    this.#leave();
    this.#work.end();
    this.#scene = null;
    if (error) this.#reject(error);
    this.#set(state);
    this.#progressListeners.clear();
    this.#previewListeners.clear();
    this.#deviceListeners.clear();
  }
}

function quietly(f: () => void): void {
  try {
    f();
  } catch {
    // A failing listener must not stop the render.
  }
}
