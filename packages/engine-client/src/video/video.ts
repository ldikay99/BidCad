// A video of a tour: `renderVideo(engine, options)` starts one and returns its job.
//
// Pictures come from the 3D view (drawn by the video worker with an engine module of its own) or from the
// path tracer, image by image: on the graphics card, and on the processor when that cannot. Image `i` shows
// the tour at exactly `i / fps` seconds. The page only passes images on, a few at a time.
import type { Film3dFile, View3dStatus } from "@bidcad/protocol";
import { type Underway, underWay } from "../activity.ts";
import { ALONE, timesOf } from "../card/alone.ts";
import type { CardShelf } from "../card/render.ts";
import { CardCancelled, type CardStage, type CardStageOptions, type CardTask } from "../card/stage.ts";
import type { CameraPose } from "../card/studio.ts";
import {
  Render3dError,
  type Render3dOptions,
  type RenderJob,
  type RenderSource,
  render3d,
} from "../render3d.ts";
import { type Container, chooseEncoding, type Encoding, evenSize, type VideoQuality } from "./codecs.ts";
import {
  FILM_NUMBERS,
  type FilmScene,
  type VideoParts,
  type VideoReply,
  type VideoRequest,
  type VideoSpent,
} from "./messages.ts";
import { isEnough, middleOf, type Pace, paceOf, RUN } from "./pace.ts";
import { CUT, lightAt, shutterAt } from "./shutter.ts";

export type VideoPicture = "view" | "realistic";
export type VideoErrorCode =
  | "bad-params"
  | "unsupported"
  | "encoder"
  | "file"
  | "gpu"
  | "crashed"
  | "cancelled";

export class VideoError extends Error {
  override readonly name = "VideoError";
  readonly code: VideoErrorCode;
  constructor(code: VideoErrorCode, message: string) {
    super(message);
    this.code = code;
  }
}

export interface VideoOptions {
  /** Handle of the tour. */
  tour: string;
  width: number;
  height: number;
  /** Images a second (default 30). */
  fps?: number;
  quality?: VideoQuality;
  /** The kind of file (default MP4). A browser that cannot make it says so: it never makes the other one. */
  container?: Container;
  picture?: VideoPicture;
  /** What a quick video leaves out to be made sooner. */
  parts?: VideoParts;
  /** How much of the time of an image the shutter is open: what the camera passes is blurred (default 0.5, as in films; 0: not). */
  motionBlur?: number;
  /** Where to write it as it is made; memory without it. */
  file?: FileSystemFileHandle | null;
  /** Realistic: for each pixel. Two are enough on the card, where images help each other; the processor takes 16 or more. */
  samples?: number;
  /** What is done with the light of every image, as JSON (default: what the animation or the drawing has). */
  grade?: string;
  device?: "auto" | "card" | "processor";
  keep?: CardShelf;
  card?: CardStageOptions;
  render?: Pick<Render3dOptions, "wasmUrl" | "workerUrl" | "workers">;
  /** The colours of the page around the model (`CanvasTheme`). */
  theme?: unknown;
  /** Longest side of the previews (default 480; 0: none), and the time between them, ms. */
  previewSize?: number;
  previewEveryMs?: number;
  signal?: AbortSignal;
  workerUrl?: string | URL;
  wasmUrl?: string | URL;
  /** The interface that draws the 3D view (tests). */
  gpu?: string;
}

export type VideoState = "preparing" | "rendering" | "paused" | "finishing" | "done" | "failed" | "cancelled";

export interface VideoProgress {
  state: VideoState;
  /** Images in the video, and how many it will have. */
  done: number;
  frames: number;
  bytes: number;
  elapsedMs: number;
  /** `null` until it is known. */
  remainingMs: number | null;
}

export interface VideoResult {
  /** The video, unless it went to `file`. */
  blob: Blob | null;
  container: Container;
  codec: string;
  width: number;
  height: number;
  fps: number;
  frames: number;
  seconds: number;
  bytes: number;
  elapsedMs: number;
  /** What made the images. */
  device: string;
  spent: VideoSpent;
}

export interface VideoJob {
  readonly result: Promise<VideoResult>;
  readonly progress: VideoProgress;
  readonly encoding: Encoding | null;
  onProgress(l: (p: VideoProgress) => void): () => void;
  /** An image of it now and then; the last one asked closes it. */
  onPreview(l: (image: ImageBitmap, index: number) => void): () => void;
  pause(): void;
  resume(): void;
  /** End it with the images it has: a shorter video. Before the first image there is nothing to keep. */
  finish(): void;
  cancel(): void;
}

export interface VideoCost {
  frames: number;
  seconds: number;
  /** One image, what comes on top once, and all of them. */
  frameMs: number;
  startMs: number;
  totalMs: number;
  /** What makes them. */
  device: string;
}

/** The shutter of a film camera is open for half of the time of an image. */
const SHUTTER = 0.5;
/** Below so many samples the images of a video help each other (`PictureSpec.swift`). */
const SWIFT = 64;
/** Images asked of the card ahead of the one that is due. */
const AHEAD = 2;
/** Times of the last images that tell how long the rest takes. */
const RECENT = 40;

const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The sun is taken to be where it was until it has moved this far, radians (a third of a degree). */
const SUN_STEP = 0.006;

/** The sun or a door is not where it was for the light `was`: the scene must be opened anew. */
function isOther(was: ReturnType<typeof lightAt>, now: ReturnType<typeof lightAt>): boolean {
  const turned = Math.max(Math.abs(now.altitude - was.altitude), Math.abs(now.azimuth - was.azimuth));
  return now.opens || turned > SUN_STEP;
}

/**
 * What comes before each image of a realistic video: `cut` for the first one of a take, `opened` where the scene is
 * opened anew.
 */
function breaksOf(poses: Float64Array, frames: number): ("" | "cut" | "opened")[] {
  let was = lightAt(poses, 0);
  return Array.from({ length: frames }, (_, i) => {
    const now = lightAt(poses, i);
    const other = isOther(was, now);
    if (other) was = now;
    if (other && i > 0) return "opened";
    return i === 0 || now.cut ? "cut" : "";
  });
}

/** Which images have none before them to help: the card makes them several times (`timesOf`). */
export function firstOnes(poses: Float64Array, frames: number): boolean[] {
  return breaksOf(poses, frames).map((b) => b !== "");
}

/**
 * The camera of image `i` in metres, from the numbers of `view3d.film`, for a scene whose exposure is `stops`.
 */
export function poseAt(poses: Float64Array, i: number, stops = lightAt(poses, i).stops): CameraPose {
  return cameraOf(
    poses.subarray(i * FILM_NUMBERS, (i + 1) * FILM_NUMBERS),
    2 ** (lightAt(poses, i).stops - stops),
  );
}

/** Where the camera of image `i` is when its shutter closes ({@link shutterAt}). */
export function untilAt(poses: Float64Array, i: number, share: number): CameraPose | null {
  const then = shutterAt(poses, i, share);
  return then && cameraOf(then, 1);
}

/** Width of the film that lenses and f-numbers are told for, metres. */
const FILM_WIDTH = 0.036;

function cameraOf(numbers: Float64Array, exposure: number): CameraPose {
  const [
    x = 0,
    y = 0,
    z = 0,
    azimuth = 0,
    elevation = 0,
    distance = 1,
    fov = 1,
    roll = 0,
    focus = 0,
    blur = 0,
  ] = numbers;
  const [sa, ca] = [Math.sin(azimuth), Math.cos(azimuth)];
  const [se, ce] = [Math.sin(elevation), Math.cos(elevation)];
  const [sr, cr] = [Math.sin(roll), Math.cos(roll)];
  const d = Math.max(0.01, distance);
  return {
    eye: [x, y, z],
    target: [x + sa * ce * d, y + ca * ce * d, z - se * d],
    // Also when it looks straight down; leaning, up goes to the right.
    up: [sa * se * cr + ca * sr, ca * se * cr - sa * sr, ce * cr],
    fov,
    exposure,
    focus,
    opening: blur > 0 ? Math.min(1, FILM_WIDTH / (4 * Math.tan(fov / 2) * blur)) : 0,
  };
}

export interface Prepared {
  file: Film3dFile;
  poses: ArrayBuffer;
  fps: number;
  size: { width: number; height: number };
}

export async function prepare(engine: RenderSource, o: VideoOptions): Promise<Prepared> {
  const fps = o.fps ?? 30;
  const ok = (v: number) => Number.isFinite(v) && v >= 16 && v <= 8192;
  if (!ok(o.width) || !ok(o.height))
    throw new VideoError("bad-params", "A video is from 16 to 8192 pixels wide and tall.");
  const size = evenSize(o);
  const film = await engine.ext("view3d.film", { tour: o.tour, fps, shape: size.width / size.height });
  if (!film.bytes) throw new VideoError("crashed", "The engine sent no cameras.");
  return { file: film.value, poses: film.bytes, fps, size };
}

/** Makes the images of the path tracer, one or a few at a time. */
export class Tracer {
  readonly #engine: RenderSource;
  readonly #o: VideoOptions;
  readonly #p: Prepared;
  readonly #poses: Float64Array;
  #stage: CardStage | null = null;
  #samples = 64;
  #grade = "";
  #tasks = new Map<number, CardTask<VideoFrame>>();
  #job: RenderJob | null = null;
  #closed = false;
  /** Images go to the card in their order. */
  #turn: Promise<void> = Promise.resolve();
  /** The light of the scene on the card. */
  #light = lightAt(new Float64Array(FILM_NUMBERS), 0);
  device = "";

  /** Only the time of its images counts. */
  readonly #timed: boolean;

  constructor(engine: RenderSource, o: VideoOptions, p: Prepared, timed = false) {
    this.#timed = timed;
    this.#engine = engine;
    this.#o = o;
    this.#p = p;
    this.#poses = new Float64Array(p.poses);
  }

  /** How many images may be asked for at once. */
  get ahead(): number {
    return this.#stage && !this.#p.file.sunMoves && !this.#p.file.opens ? AHEAD : 1;
  }

  /** How many times an image is made that has none before it to help. */
  get times(): number {
    return this.#stage && this.#samples < SWIFT ? timesOf(this.#samples) : 1;
  }

  async open(): Promise<void> {
    if (this.#o.device !== "processor") {
      try {
        await this.#onCard();
        return;
      } catch (e) {
        if (this.#o.device === "card" || e instanceof CardCancelled || this.#closed) throw e;
      }
    }
    await this.#onProcessor();
  }

  async #scene(i = 0) {
    const { width, height } = this.#p.size;
    this.#light = lightAt(this.#poses, i);
    const reply = await this.#engine.ext("view3d.scene", {
      hidden: true,
      moment: { tour: this.#o.tour, time: i / this.#p.fps },
      shape: width / height,
    });
    if (!reply.bytes) throw new VideoError("crashed", "The engine sent no scene.");
    this.#samples = Math.max(1, Math.round(this.#o.samples ?? reply.value.samples));
    this.#grade = this.#o.grade ?? reply.value.grade;
    return reply.bytes;
  }

  async #onCard(): Promise<void> {
    // Loaded with the first realistic video only.
    const { CardStage: Stage } = await import("../card/stage.ts");
    const scene = await this.#scene();
    const stage = this.#o.keep
      ? await this.#o.keep.take(scene, this.#o.card)
      : await Stage.open(scene, this.#o.card);
    this.#stage = stage;
    if (this.#closed) this.close();
    stage.cut();
    this.device = stage.card || "WebGPU";
  }

  async #onProcessor(): Promise<void> {
    await this.#scene();
    this.device = "";
  }

  /** Take the next shot, or the scene with its new sun, to the card once the images before are done. */
  async #before(stage: CardStage, i: number): Promise<void> {
    const now = lightAt(this.#poses, i);
    const moved = isOther(this.#light, now);
    if (i > 0 && !now.cut && !moved) return;
    await Promise.allSettled([...this.#tasks.values()].map((t) => t.result));
    if (moved) await stage.load(await this.#scene(i));
    if (now.cut) stage.cut();
  }

  /** Give image `i` to the card, after the one before it. */
  async #give(stage: CardStage, i: number): Promise<CardTask<VideoFrame>> {
    const before = this.#turn;
    let done: () => void = () => {};
    this.#turn = new Promise((resolve) => {
      done = resolve;
    });
    try {
      await before;
      if (this.#closed) throw new CardCancelled("The video was cancelled.");
      await this.#before(stage, i);
      const { fps, size } = this.#p;
      const at = Math.round((i * 1e6) / fps);
      const camera = poseAt(this.#poses, i, this.#light.stops);
      const until = untilAt(this.#poses, i, this.#o.motionBlur ?? SHUTTER);
      if (until) camera.until = until;
      const spec = {
        camera,
        ...size,
        samples: this.#samples,
        swift: this.#samples < SWIFT,
        ...(this.#timed ? { once: true } : {}),
        seed: i + 1,
        time: i / fps,
        grade: this.#grade,
      };
      const task = stage.frame(spec, at, Math.round(((i + 1) * 1e6) / fps) - at);
      this.#tasks.set(i, task);
      return task;
    } finally {
      done();
    }
  }

  /** Image `i`; when the card gives up the processor goes on. */
  async image(i: number): Promise<VideoFrame | ImageBitmap> {
    const stage = this.#stage;
    if (stage) {
      try {
        const task = await this.#give(stage, i);
        return await task.result;
      } catch (e) {
        if (e instanceof CardCancelled || this.#o.device === "card" || this.#closed) throw e;
        this.#release();
        await this.#onProcessor();
      } finally {
        this.#tasks.delete(i);
      }
    }
    // One at a time: it takes all the processor may use.
    while (this.#job) await this.#job.result.catch(() => undefined);
    const moment = { tour: this.#o.tour, time: i / this.#p.fps };
    const source: RenderSource = {
      ext: ((method: string, params: object) =>
        this.#engine.ext(
          method as "view3d.scene",
          { ...params, moment } as never,
        )) as unknown as RenderSource["ext"],
    };
    const job = render3d(source, {
      ...this.#o.render,
      ...this.#p.size,
      samples: Math.max(ALONE, this.#samples),
      seed: i + 1,
      grade: this.#grade,
      previewSize: 1,
    });
    this.#job = job;
    try {
      const { image, blob } = await job.result;
      return image ?? (await createImageBitmap(blob));
    } finally {
      this.#job = null;
    }
  }

  pause(on: boolean): void {
    for (const t of this.#tasks.values()) on ? t.pause() : t.resume();
    if (on) this.#job?.pause();
    else this.#job?.resume();
  }

  #release(): void {
    const stage = this.#stage;
    this.#stage = null;
    for (const t of this.#tasks.values()) t.cancel();
    if (!stage) return;
    if (this.#o.keep) this.#o.keep.give(stage);
    else stage.close();
  }

  close(): void {
    this.#closed = true;
    this.#release();
    this.#job?.cancel();
  }
}

/** A quick video is measured at so many places of its tour at most. */
const PLACES = 4;

/** The cameras of a few images of a video: short runs of them, the first where it begins, as every video does. */
export function fewOf(poses: Float64Array, frames: number): Float64Array<ArrayBuffer> {
  const run = Math.min(RUN, frames);
  const places = Math.min(PLACES, Math.max(1, Math.floor(frames / run)));
  const out = new Float64Array(places * run * FILM_NUMBERS);
  for (let k = 0; k < places; k++) {
    const first = Math.min(frames - run, Math.floor((k * frames) / places));
    const at = k * run * FILM_NUMBERS;
    out.set(poses.subarray(first * FILM_NUMBERS, (first + run) * FILM_NUMBERS), at);
    // Each run is a shot of its own.
    out[at + CUT] = 1;
  }
  return out;
}

/** Images of a realistic video that are timed at most; no more once they took so long together, ms. */
const TIMED = 3;
const LONG = 2500;

/**
 * What the images of a realistic video take on the card. `make` makes image `i` once, with or without others that
 * help, and tells its time: it is much the same all over a tour. `kept`: the card keeps its scene for the video.
 */
async function cardCost(
  poses: Float64Array,
  breaks: readonly string[],
  times: number,
  kept: boolean,
  make: (i: number) => Promise<number>,
): Promise<{ frameMs: number; startMs: number }> {
  const opened = breaks.indexOf("opened");
  // Gets the card ready. In a tour that moves doors or the sun it opens the scene for the second time: the first
  // time also took what is loaded and built only once.
  const first = await make(Math.max(0, opened));
  // While a door moves every image does so, but not the one before; the sun is now where it is.
  const after = opened > 0 && lightAt(poses, opened).opens ? opened - 1 : opened;
  const all: number[] = [];
  for (let k = 0, spent = 0; k < TIMED && spent < LONG; k++) {
    const ms = await make(opened < 0 ? Math.floor(((k + 0.5) * breaks.length) / TIMED) : after);
    all.push(ms);
    spent += ms;
  }
  const frameMs = middleOf(all);
  const sceneMs = opened < 0 ? 0 : Math.max(0, first - frameMs);
  const alone = breaks.filter((b) => b !== "").length;
  // The scene that is kept is now not that of the first image.
  const anew = breaks.filter((b) => b === "opened").length + (kept ? 1 : 0);
  return { frameMs, startMs: frameMs * (times - 1) * alone + sceneMs * anew };
}

/**
 * Make a few images of a video to know how long all of them take: of a realistic one two to four, of a quick
 * one until the images that need not wait for the card take the same at two places.
 */
export async function measureVideo(engine: RenderSource, o: VideoOptions): Promise<VideoCost> {
  if (o.picture !== "realistic") {
    const job = new Job(engine, { ...o, file: null, previewSize: 0 }, true);
    const r = await job.result;
    const { frames, seconds } = job.whole;
    const { pace } = job;
    const frameMs = pace?.frameMs ?? r.elapsedMs / Math.max(1, r.frames);
    // So short that all of it was made: that is its time.
    const startMs = pace?.startMs ?? 0;
    return { frames, seconds, frameMs, startMs, totalMs: startMs + frameMs * frames, device: r.device };
  }
  const p = await prepare(engine, o);
  const tracer = new Tracer(engine, o, p, true);
  const stop = () => tracer.close();
  o.signal?.addEventListener("abort", stop, { once: true });
  const make = async (i: number) => {
    if (o.signal?.aborted) throw new VideoError("cancelled", "The video was cancelled.");
    const begun = performance.now();
    (await tracer.image(i)).close();
    return performance.now() - begun;
  };
  try {
    const asked = performance.now();
    await tracer.open();
    // The scene stays on the card for the video when it is kept.
    const openMs = o.keep ? 0 : performance.now() - asked;
    const { frames, seconds } = p.file;
    const poses = new Float64Array(p.poses);
    const breaks = breaksOf(poses, frames);
    // The card may give up on the way: then the image that the processor made instead tells the time.
    let other: number | null = null;
    const makeOnCard = async (i: number) => {
      if (other !== null) return other;
      const ms = await make(i);
      if (tracer.device === "") other = ms;
      return ms;
    };
    const card =
      tracer.device !== "" ? await cardCost(poses, breaks, tracer.times, !!o.keep, makeOnCard) : null;
    const frameMs = other ?? card?.frameMs ?? (await make(Math.floor(frames / 2)));
    const startMs = openMs + (other === null ? (card?.startMs ?? 0) : 0);
    return { frames, seconds, frameMs, startMs, totalMs: startMs + frameMs * frames, device: tracer.device };
  } catch (e) {
    throw o.signal?.aborted ? new VideoError("cancelled", "The video was cancelled.") : asError(e);
  } finally {
    o.signal?.removeEventListener("abort", stop);
    tracer.close();
  }
}

export function renderVideo(engine: RenderSource, options: VideoOptions): VideoJob {
  return new Job(engine, options);
}

function asError(e: unknown): Error {
  if (e instanceof VideoError) return e;
  if (e instanceof CardCancelled || (e instanceof Render3dError && e.code === "cancelled"))
    return new VideoError("cancelled", "The video was cancelled.");
  return new VideoError("crashed", text(e));
}

class Job implements VideoJob {
  readonly result: Promise<VideoResult>;
  readonly #engine: RenderSource;
  readonly #o: VideoOptions;
  readonly #progress = new Set<(p: VideoProgress) => void>();
  readonly #previews = new Set<(image: ImageBitmap, index: number) => void>();
  #resolve: (r: VideoResult) => void = () => undefined;
  #reject: (e: Error) => void = () => undefined;
  #state: VideoState = "preparing";
  #worker: Worker | null = null;
  #tracer: Tracer | null = null;
  #prepared: Prepared | null = null;
  #encoding: Encoding | null = null;
  /** Only a few images of it are made. */
  readonly #few: boolean;
  readonly #work: Underway = underWay("film");
  /** All of the video, also when only a few images of it are made. */
  whole = { frames: 0, seconds: 0 };
  /** When the work on each of the few began, ms since the video was asked for. */
  readonly #begun: number[] = [];
  readonly #asked = performance.timeOrigin + performance.now();
  #device = "";
  #done = 0;
  #bytes = 0;
  /** It ends with the images it has. */
  #enough = false;
  /** How many more images the worker takes, and who waits for that. */
  #room = 0;
  #roomy: () => void = () => undefined;
  /** When each of the last images was done, in working time. */
  #times: { at: number; done: number }[] = [];
  #active = 0;
  #startedAt: number | null = performance.now();
  readonly #abort = () => this.cancel();

  constructor(engine: RenderSource, options: VideoOptions, few = false) {
    this.#engine = engine;
    this.#o = options;
    this.#few = few;
    this.result = new Promise((resolve, reject) => {
      this.#resolve = resolve;
      this.#reject = reject;
    });
    this.result.catch(() => undefined);
    if (options.signal?.aborted) {
      this.cancel();
      return;
    }
    options.signal?.addEventListener("abort", this.#abort, { once: true });
    void this.#run().catch((e: unknown) => this.#fail(asError(e)));
  }

  /** What its few images tell; `null` when none of them was free of waiting for the card. */
  get pace(): Pace | null {
    return paceOf(this.#begun);
  }

  get encoding(): Encoding | null {
    return this.#encoding;
  }

  get progress(): VideoProgress {
    const frames = this.#prepared?.file.frames ?? 0;
    const first = this.#times[0];
    const last = this.#times.at(-1);
    const known = first && last && last.done > first.done && !this.#over;
    return {
      state: this.#state,
      done: this.#done,
      frames,
      bytes: this.#bytes,
      elapsedMs: this.#elapsed(),
      remainingMs: known ? ((last.at - first.at) / (last.done - first.done)) * (frames - this.#done) : null,
    };
  }

  onProgress(l: (p: VideoProgress) => void): () => void {
    this.#progress.add(l);
    return () => this.#progress.delete(l);
  }
  onPreview(l: (image: ImageBitmap, index: number) => void): () => void {
    this.#previews.add(l);
    return () => this.#previews.delete(l);
  }

  pause(): void {
    if (this.#state !== "rendering") return;
    this.#clock(false);
    this.#set("paused");
    this.#tracer?.pause(true);
    this.#send({ type: "control", what: "pause" });
  }
  resume(): void {
    if (this.#state !== "paused") return;
    this.#clock(true);
    this.#set("rendering");
    this.#tracer?.pause(false);
    this.#send({ type: "control", what: "resume" });
  }
  finish(): void {
    if (this.#state === "paused") this.resume();
    if (this.#state !== "rendering") return;
    if (this.#done === 0) {
      this.cancel();
      return;
    }
    this.#enough = true;
    this.#set("finishing");
    this.#send({ type: "control", what: "finish" });
    this.#roomy();
  }
  cancel(): void {
    this.#fail(new VideoError("cancelled", "The video was cancelled."));
  }

  get #over(): boolean {
    return this.#state === "done" || this.#state === "failed" || this.#state === "cancelled";
  }

  async #run(): Promise<void> {
    const o = this.#o;
    const p = await prepare(this.#engine, o);
    if (this.#over) return;
    this.whole = { frames: p.file.frames, seconds: p.file.seconds };
    if (this.#few) {
      p.poses = fewOf(new Float64Array(p.poses), p.file.frames).buffer;
      p.file = { ...p.file, frames: p.poses.byteLength / (8 * FILM_NUMBERS) };
    }
    this.#prepared = p;
    this.#work.plan(p.file.frames);
    this.#emit();
    const encoding = await chooseEncoding(
      { ...p.size, fps: p.fps, quality: o.quality ?? "good" },
      o.container,
    );
    if (!encoding)
      throw new VideoError(
        "unsupported",
        `This browser cannot make ${o.container === "webm" ? "a WebM" : "an MP4"} video of this size. Choose the other kind of file, a smaller size or another browser.`,
      );
    this.#encoding = encoding;
    const realistic = o.picture === "realistic";
    let film: FilmScene | null = null;
    const transfer: Transferable[] = [];
    if (realistic) {
      this.#tracer = new Tracer(this.#engine, o, p);
      await this.#tracer.open();
      this.#device = this.#tracer.device;
    } else {
      const [scene, status] = await Promise.all([
        this.#engine.ext("view3d.scene", { hidden: false, moment: { tour: o.tour, time: 0 }, film: true }),
        this.#engine.ext("view3d.info", undefined),
      ]);
      if (!scene.bytes) throw new VideoError("crashed", "The engine sent no scene.");
      film = {
        scene: scene.bytes,
        poses: p.poses,
        shutter: o.motionBlur ?? SHUTTER,
        look: {
          view: (status.value as View3dStatus).view,
          layers: p.file.layers,
          theme: o.theme ?? null,
          tracks: p.file.tracks,
          ...(o.parts ? { parts: o.parts } : {}),
        },
        ...(o.wasmUrl === undefined ? {} : { wasmUrl: String(o.wasmUrl) }),
        ...(o.gpu === undefined ? {} : { gpu: o.gpu }),
      };
      transfer.push(scene.bytes, p.poses);
    }
    if (this.#over) return;
    this.#start(
      {
        type: "open",
        ...p.size,
        fps: p.fps,
        frames: p.file.frames,
        encoding,
        file: o.file ?? null,
        film,
        previewSize: o.previewSize ?? 480,
        previewEveryMs: o.previewEveryMs ?? 400,
        measure: this.#few,
      },
      transfer,
    );
    if (this.#tracer) await this.#trace(this.#tracer, p.file.frames);
  }

  #start(open: VideoRequest, transfer: Transferable[]): void {
    const custom = this.#o.workerUrl;
    // The literal form, so bundlers emit the worker (see `client.ts`).
    const worker =
      custom === undefined
        ? new Worker(new URL("./videoWorker.ts", import.meta.url), { type: "module", name: "bidcad-video" })
        : new Worker(custom, { type: "module", name: "bidcad-video" });
    this.#worker = worker;
    worker.onerror = (e) => {
      e.preventDefault();
      this.#fail(new VideoError("crashed", e.message || "The worker of the video could not be loaded."));
    };
    worker.onmessage = (e: MessageEvent<VideoReply>) => this.#told(e.data);
    this.#send(open, transfer);
  }

  /** Send the images of the path tracer in their order, as many at once as there is room for. */
  async #trace(tracer: Tracer, frames: number): Promise<void> {
    const made: Promise<VideoFrame | ImageBitmap>[] = [];
    let asked = 0;
    try {
      for (let i = 0; i < frames; i++) {
        while (asked < frames && made.length < tracer.ahead) {
          const image = tracer.image(asked++);
          image.catch(() => undefined);
          made.push(image);
        }
        const next = await made.shift();
        while (this.#room <= 0 && !this.#over && !this.#enough)
          await new Promise<void>((resolve) => {
            this.#roomy = resolve;
          });
        if (!next) return;
        if (this.#over || this.#enough) {
          next.close();
          return;
        }
        this.#device = tracer.device;
        this.#room -= 1;
        this.#send({ type: "frame", index: i, frame: next }, [next]);
      }
    } finally {
      for (const m of made) void m.then((f) => f.close()).catch(() => undefined);
      tracer.close();
    }
  }

  #told(m: VideoReply): void {
    if (this.#over) {
      if (m.type === "preview") m.image.close();
      return;
    }
    switch (m.type) {
      case "open":
        if (m.drawn) this.#device = m.drawn;
        // Until it says otherwise it takes two.
        this.#room = AHEAD;
        this.#roomy();
        this.#times = [];
        this.#set("rendering");
        return;
      case "begun":
        this.#begun.push(m.at - this.#asked);
        if (!this.#enough && isEnough(this.#begun)) {
          this.#enough = true;
          this.#send({ type: "control", what: "finish" });
        }
        return;
      case "progress": {
        if (m.done > this.#done) this.#work.step(m.done - this.#done);
        this.#done = m.done;
        this.#bytes = m.bytes;
        this.#room = m.room;
        this.#roomy();
        // The first image waits for pipelines and textures: its time says nothing about the others.
        if (m.done > 0) this.#times.push({ at: this.#elapsed(), done: m.done });
        if (this.#times.length > RECENT) this.#times.shift();
        if (m.done >= (this.#prepared?.file.frames ?? 0) && this.#state === "rendering")
          this.#set("finishing");
        else this.#emit();
        return;
      }
      case "preview": {
        const to = [...this.#previews];
        if (to.length === 0) m.image.close();
        for (const l of to) quietly(() => l(m.image, m.index));
        return;
      }
      case "failed":
        this.#fail(new VideoError(m.reason === "crash" ? "crashed" : m.reason, m.message));
        return;
      case "done": {
        const p = this.#prepared;
        const e = this.#encoding;
        if (!p || !e) return;
        this.#clock(false);
        this.#bytes = m.bytes;
        this.#done = m.frames;
        this.#resolve({
          blob: m.blob,
          container: e.container,
          codec: e.config.codec,
          ...p.size,
          fps: p.fps,
          frames: m.frames,
          seconds: m.frames / p.fps,
          bytes: m.bytes,
          elapsedMs: this.#active,
          device: this.#device,
          spent: m.spent,
        });
        this.#end("done");
      }
    }
  }

  #send(m: VideoRequest, transfer: Transferable[] = []): void {
    this.#worker?.postMessage(m, transfer);
  }

  #elapsed(): number {
    return this.#active + (this.#startedAt === null ? 0 : performance.now() - this.#startedAt);
  }
  #clock(run: boolean): void {
    this.#active = this.#elapsed();
    this.#startedAt = run ? performance.now() : null;
  }
  #set(state: VideoState): void {
    this.#state = state;
    this.#emit();
  }
  #emit(): void {
    const p = this.progress;
    for (const l of [...this.#progress]) quietly(() => l(p));
  }

  #fail(e: Error): void {
    if (this.#over) return;
    this.#reject(e);
    this.#end(e instanceof VideoError && e.code === "cancelled" ? "cancelled" : "failed");
  }

  #end(state: VideoState): void {
    this.#work.end();
    this.#clock(false);
    this.#o.signal?.removeEventListener("abort", this.#abort);
    this.#set(state);
    this.#roomy();
    this.#tracer?.close();
    const worker = this.#worker;
    this.#worker = null;
    if (worker) {
      worker.onmessage = null;
      worker.onerror = null;
      if (state === "done") worker.terminate();
      else {
        // Time to throw away what it wrote.
        worker.postMessage({ type: "control", what: "cancel" } satisfies VideoRequest);
        setTimeout(() => worker.terminate(), 1500);
      }
    }
    this.#progress.clear();
    this.#previews.clear();
  }
}

function quietly(f: () => void): void {
  try {
    f();
  } catch {
    // A failing listener must not stop the video.
  }
}
