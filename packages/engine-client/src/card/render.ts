// Realistic pictures on the fastest device there is: the graphics card when it can, the processor's workers
// (`render3d.ts`) when it cannot, and the caller is told which and why.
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
  /** The card's worker (tests, other places of the files). */
  card?: CardStageOptions;
}

export interface PictureJob extends RenderJob {
  /** `null` until it is known; it changes when the card gives up half way. */
  readonly device: RenderDevice | null;
  onDevice(l: (d: RenderDevice) => void): () => void;
}

const MAX_SAMPLES = 65_536;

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
    const reply = await this.#engine.ext("view3d.scene", {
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
    this.#samples = samples;
    this.#size = renderSize(o, file);
    this.#prepared = { done: 1, total: 2 };
    this.#emit();
    const stage = await CardStage.open(reply.bytes, o.card ?? {});
    if (this.#over) {
      stage.close();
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
      },
      {
        previewSize: o.previewSize ?? 1600,
        previewEveryMs: o.previewEveryMs ?? 700,
        onProgress: (fraction, n) => {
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
    const { blob, image, samples: got } = await this.#task.result;
    if (this.#over) {
      image.close();
      return;
    }
    this.#clock(false);
    this.#done = got;
    this.#fraction = 1;
    this.#resolve({ blob, image, ...this.#size, samples: got, elapsedMs: this.#active, camera: file.camera });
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
    const { device: _, card: __, ...options } = this.#options;
    const job = render3d(this.#engine, options);
    this.#other = job;
    for (const l of this.#progressListeners) job.onProgress(l);
    for (const l of this.#previewListeners) job.onPreview(l);
    this.#tell({ on: "processor", why });
    job.result.then(this.#resolve, this.#reject);
  }

  #leave(): void {
    this.#options.signal?.removeEventListener("abort", this.#abort);
    this.#stage?.close();
    this.#stage = null;
    this.#task = null;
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
