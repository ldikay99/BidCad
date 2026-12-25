// The page's side of the path tracer on the graphics card: a worker that holds one scene and makes pictures,
// a live view and video frames of it.
import type { LiveSpec } from "./live.ts";
import type { CardReply, CardRequest } from "./messages.ts";
import type { CardCamera, PictureSpec } from "./studio.ts";

/** The card cannot do it (there is none, it stopped, it has no room): make the picture on the processor. */
export class CardUnavailable extends Error {
  override readonly name = "CardUnavailable";
}
/** The scene or the request is wrong: the processor would say the same. */
export class CardRefused extends Error {
  override readonly name = "CardRefused";
}
export class CardCancelled extends Error {
  override readonly name = "CardCancelled";
}

export interface CardStageOptions {
  /** The worker module and the wasm (default: this package's). */
  workerUrl?: string | URL;
  wasmUrl?: string | URL;
  /** How the worker is made (tests). */
  createWorker?: () => Worker;
}

export interface CardPicture {
  /** The picture as a PNG file, and to draw: the caller closes the bitmap. */
  blob: Blob;
  image: ImageBitmap;
  samples: number;
  /** Its light, when it was asked for: eight bytes a pixel, for a `Darkroom`. */
  light: ArrayBuffer | null;
}

/** A picture being made. */
export interface CardTask<T> {
  readonly result: Promise<T>;
  pause(): void;
  resume(): void;
  /** End with the samples there are. */
  stop(): void;
  cancel(): void;
}

export interface CardWatch {
  /** `samples`: those every pixel has; `null` when only the fraction moved. */
  onProgress?: (fraction: number, samples: number | null) => void;
  /** The picture so far; the caller closes it. */
  onPreview?: (image: ImageBitmap, samples: number) => void;
  /** Longest side of previews (default 1600; 0: none) and the time between them, ms (default 700). */
  previewSize?: number;
  previewEveryMs?: number;
  /** Samples of the first one (default 1), and how many times longer each wait is than the last (default 1). */
  previewFrom?: number;
  previewSlower?: number;
  /** Hand over the light of the finished picture as well. */
  light?: boolean;
  /** Keep the light on the card, for `grade`; there is no file then. */
  keep?: boolean;
  /** The picture with the grade asked for last (`grade`); the caller closes it. */
  onGraded?: (image: ImageBitmap) => void;
}

interface Waiting {
  resolve: (r: never) => void;
  reject: (e: Error) => void;
  watch: CardWatch;
}

/** Nothing heard from the worker for this long while it has work: it is dead, ms. */
const SILENT_MS = 20_000;

export class CardStage {
  readonly #worker: Worker;
  readonly #waiting = new Map<number, Waiting>();
  #next = 1;
  #heard = performance.now();
  #timer: ReturnType<typeof setInterval> | null = null;
  #dead: Error | null = null;
  /** The last picture that may be graded again. */
  #graded: { id: number; tell: (image: ImageBitmap) => void } | null = null;
  readonly #lights = new Map<
    number,
    (l: { width: number; height: number; light: ArrayBuffer } | null) => void
  >();
  #live: ((samples: number, ms: number) => void) | null = null;
  #card = "";
  readonly #wasmUrl: string | null;
  #opening: { resolve: () => void; reject: (e: Error) => void } | null = null;

  private constructor(options: CardStageOptions) {
    const custom = options.workerUrl;
    this.#wasmUrl = options.wasmUrl === undefined ? null : String(options.wasmUrl);
    // The literal form, so bundlers emit the worker (see `client.ts`). Its name keeps its file apart from
    // the engine's worker in the build (offline cache and size budgets).
    this.#worker =
      options.createWorker?.() ??
      (custom === undefined
        ? new Worker(new URL("./cardWorker.ts", import.meta.url), { type: "module", name: "bidcad-card" })
        : new Worker(custom, { type: "module", name: "bidcad-card" }));
    this.#worker.onerror = (e) => {
      e.preventDefault();
      this.#end(new CardUnavailable(e.message || "The worker of the graphics card could not be loaded."));
    };
    this.#worker.onmessageerror = () =>
      this.#end(new CardUnavailable("A message of the worker could not be read."));
    this.#worker.onmessage = (e: MessageEvent<CardReply>) => {
      const m = e.data;
      if (m.type === "open") {
        this.#card = m.card;
        this.#opening?.resolve();
        this.#opening = null;
      } else if (m.type === "refused") {
        this.#end(m.card ? new CardUnavailable(m.message) : new CardRefused(m.message));
      } else this.#told(m);
    };
  }

  /**
   * Take a scene (the bytes of the engine's `view3d.scene`) to the card. Rejects with `CardUnavailable` or
   * `CardRefused`.
   */
  static async open(scene: ArrayBuffer, options: CardStageOptions = {}, tracks = ""): Promise<CardStage> {
    const s = new CardStage(options);
    await s.load(scene, tracks);
    return s;
  }

  /**
   * Put a scene in place of the one on the card; rejects as `open` does, and the stage is then gone. When only
   * its cameras differ, the worker keeps what is there and this takes a moment. `tracks`: those of the tour (JSON) for a
   * film in which something moves; its frames have that where it is at their `time`.
   */
  load(scene: ArrayBuffer, tracks = ""): Promise<void> {
    return new Promise((resolve, reject) => {
      if (this.#dead) {
        reject(this.#dead);
        return;
      }
      this.#opening = { resolve, reject };
      const more = { ...(tracks ? { tracks } : {}), ...(this.#wasmUrl ? { wasmUrl: this.#wasmUrl } : {}) };
      this.#send({ type: "open", scene, ...more }, [scene]);
    });
  }

  /** Maker and model of the card, as far as the browser tells. */
  get card(): string {
    return this.#card;
  }

  /** `false` once it is closed or the card gave up: nothing more can be made with it. */
  get alive(): boolean {
    return this.#dead === null;
  }

  picture(spec: PictureSpec, watch: CardWatch = {}): CardTask<CardPicture> {
    const previews = watch.onPreview ? (watch.previewSize ?? 1600) : 0;
    return this.#task<CardPicture>(watch, (id) => ({
      type: "picture",
      id,
      spec,
      previewSize: previews,
      previewEveryMs: watch.previewEveryMs ?? 700,
      ...(watch.previewFrom === undefined ? {} : { previewFrom: watch.previewFrom }),
      ...(watch.previewSlower === undefined ? {} : { previewSlower: watch.previewSlower }),
      ...(watch.light ? { light: true } : {}),
      ...(watch.keep ? { keep: true } : {}),
    }));
  }

  /**
   * Another grade (JSON) for the picture made with `keep` or `light` last, on its way or finished: its
   * `onGraded` hears of it. Nothing is traced again.
   */
  grade(grade: string): void {
    if (this.#graded !== null) this.#send({ type: "grade", id: this.#graded.id, grade });
  }

  /** The light of that picture as it is now, for a `Darkroom`; `null` when there is none just now. */
  light(): Promise<{ width: number; height: number; light: ArrayBuffer } | null> {
    if (this.#graded === null || this.#dead !== null) return Promise.resolve(null);
    const id = this.#next++;
    return new Promise((resolve) => {
      this.#lights.set(id, resolve);
      this.#send({ type: "light", id });
    });
  }

  /**
   * A frame of a video, times in microseconds. It stays on the card, ready for an encoder; the caller closes
   * it. Frames are made in the order they are asked for: ask for the next before the last is there.
   */
  frame(spec: PictureSpec, timestamp: number, duration: number): CardTask<VideoFrame> {
    return this.#task<VideoFrame>({}, (id) => ({ type: "frame", id, spec, timestamp, duration }));
  }

  /** The next frame begins another take: its brightness does not follow the last one's. */
  cut(): void {
    this.#send({ type: "cut" });
  }

  /** Show the scene in a canvas (`canvas.transferControlToOffscreen()`); `null` ends it. */
  live(
    canvas: OffscreenCanvas | null,
    spec: LiveSpec,
    onRefined?: (samples: number, ms: number) => void,
  ): void {
    this.#live = canvas ? (onRefined ?? null) : null;
    this.#send({ type: "live", canvas, spec }, canvas ? [canvas] : []);
  }

  /** Move the camera of the live view, or change its size and quality. */
  look(camera?: CardCamera, spec?: Partial<LiveSpec>): void {
    this.#send({ type: "look", ...(camera !== undefined ? { camera } : {}), ...(spec ? { spec } : {}) });
  }

  close(): void {
    this.#send({ type: "close" });
    this.#end(new CardCancelled("The scene was closed."));
  }

  #send(m: CardRequest, transfer: Transferable[] = []): void {
    if (!this.#dead) this.#worker.postMessage(m, transfer);
  }

  #task<T>(watch: CardWatch, request: (id: number) => CardRequest): CardTask<T> {
    const id = this.#next++;
    const result = new Promise<T>((resolve, reject) => {
      if (this.#dead) {
        reject(this.#dead);
        return;
      }
      this.#waiting.set(id, { resolve: resolve as (r: never) => void, reject, watch });
      if (watch.onGraded) this.#graded = { id, tell: watch.onGraded };
    });
    result.catch(() => undefined);
    this.#heard = performance.now();
    this.#timer ??= setInterval(() => this.#listen(), 1000);
    this.#send(request(id));
    const control = (what: "pause" | "resume" | "stop" | "cancel") => () => {
      this.#paused = what === "pause";
      this.#send({ type: "control", id, what });
    };
    return {
      result,
      pause: control("pause"),
      resume: control("resume"),
      stop: control("stop"),
      cancel: control("cancel"),
    };
  }

  #paused = false;

  #listen(): void {
    if (this.#waiting.size === 0 || this.#paused) this.#heard = performance.now();
    else if (performance.now() - this.#heard > SILENT_MS)
      this.#end(new CardUnavailable("The graphics card stopped answering."));
  }

  #told(m: CardReply): void {
    this.#heard = performance.now();
    if (m.type === "live") {
      this.#live?.(m.samples, m.ms);
      return;
    }
    if (m.type === "open" || m.type === "refused") return;
    if (m.type === "failed" && m.id === 0) {
      this.#end(new CardUnavailable(m.message));
      return;
    }
    if (m.type === "graded") {
      if (this.#graded?.id === m.id) this.#graded.tell(m.image);
      else m.image.close();
      return;
    }
    const lit = this.#lights.get(m.id);
    if (lit !== undefined && (m.type === "light" || m.type === "failed")) {
      this.#lights.delete(m.id);
      const { width, height, light } = m.type === "light" ? m : { width: 0, height: 0, light: null };
      lit(light === null ? null : { width, height, light });
      return;
    }
    const w = this.#waiting.get(m.id);
    if (!w) {
      if (m.type === "preview" || m.type === "picture") m.image.close();
      if (m.type === "frame") m.frame.close();
      return;
    }
    switch (m.type) {
      case "progress":
        w.watch.onProgress?.(m.fraction, m.samples);
        return;
      case "preview":
        if (w.watch.onPreview) w.watch.onPreview(m.image, m.samples);
        else m.image.close();
        return;
      case "picture":
        // (Without a file when it only shows: `keep`.)
        w.resolve({
          blob: m.blob ?? new Blob(),
          image: m.image,
          samples: m.samples,
          light: m.light,
        } as never);
        break;
      case "frame":
        w.resolve(m.frame as never);
        break;
      case "failed":
        if (m.reason === "cancelled") w.reject(new CardCancelled(m.message));
        else {
          // A card that stopped once is not trusted with the rest.
          this.#end(new CardUnavailable(m.message));
          return;
        }
    }
    this.#waiting.delete(m.id);
  }

  #end(why: Error): void {
    if (this.#dead) return;
    this.#dead = why;
    this.#worker.terminate();
    if (this.#timer !== null) clearInterval(this.#timer);
    this.#opening?.reject(why);
    this.#opening = null;
    for (const w of this.#waiting.values()) w.reject(why);
    this.#waiting.clear();
    for (const lit of this.#lights.values()) lit(null);
    this.#lights.clear();
  }
}
