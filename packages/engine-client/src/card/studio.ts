// A scene on the graphics card, and everything made of it: single pictures, a view that gets better while the
// camera rests, and the frames of a video. The scene and the light found in it stay on the card, so what
// changes between pictures is only the camera (ADR-0008).
import { ALONE, timesOf } from "./alone.ts";
import { Developer, PICTURE_FORMAT } from "./developer.ts";
import { type Card, openCard } from "./device.ts";
import type { FinishModule } from "./finisher.ts";
import { TextureUse } from "./flags.ts";
import { CardTracer, type Film, type PackedScene, type PackedView } from "./tracer.ts";
import { CardLost, PLAIN, type Tally, Work } from "./work.ts";

/** A camera anywhere in the scene, in metres; what the page may send. */
export interface CameraPose {
  eye: [number, number, number];
  target: [number, number, number];
  up?: [number, number, number];
  /** Horizontal field of view, radians. */
  fov: number;
  /** Width of a parallel projection, metres (0: perspective). */
  ortho?: number;
  exposure?: number;
  /** Metres from the eye to what is sharp, and radius of the opening of the lens (0 or left out: all is sharp). */
  focus?: number;
  opening?: number;
  /** Where it is when the shutter closes; it was as far on the other side when it opened. */
  until?: Omit<CameraPose, "until">;
}
/** The scene's active camera, one of its cameras by index, or anywhere. */
export type CardCamera = "active" | number | CameraPose;

export interface PictureSpec {
  camera: CardCamera;
  width: number;
  height: number;
  /** Per pixel. */
  samples: number;
  seed?: number;
  /** Clean the grain (default true). */
  denoise?: boolean;
  /** The same brightness for every picture. */
  fixedExposure?: boolean;
  /** What is done with the finished light (`render.grade`), as JSON; empty or left out: nothing. */
  grade?: string;
  /**
   * For frames of a video with few samples: the frames before make them smooth, and the lens and the shutter
   * blur by distance.
   */
  swift?: boolean;
  /** Made once also without a frame before it to help: only its time counts, not its picture. */
  once?: boolean;
  /** The moment shown, seconds: moving materials follow it. That of the scene when left out. */
  time?: number;
}

export interface PictureWatch {
  signal?: AbortSignal;
  /** The grade of the moment, when it may change on the way. */
  grade?: () => string;
  /** Keep the light of the picture for `regrade` and `light`. */
  keep?: boolean;
  /**
   * After every piece of work, some ten times a second or more: the share that is done and the samples that
   * every pixel has. `show` develops what is there. `false` ends the picture with the samples it has.
   */
  onPart?: (
    share: number,
    samples: number,
    show: (clean: boolean) => Promise<GPUTexture>,
  ) => true | Promise<boolean>;
}

/** The wasm module, as far as it is needed here. */
export interface TraceModule extends FinishModule {
  kernelSource(which: number, living: boolean, copies: boolean): string;
  CardScene: {
    new (scene: Uint8Array, room: number): Scene;
    forFilm?(scene: Uint8Array, room: number, tracks: string): Scene;
  };
  CardView: {
    // biome-ignore lint/suspicious/noExplicitAny: the module's own classes, opaque here
    new (scene: any, camera: number, width: number, height: number, fixed: boolean): StudioView;
    // biome-ignore lint/suspicious/noExplicitAny: the same
    look(scene: any, pose: Float64Array, width: number, height: number, fixed: boolean): StudioView;
  };
}
type Scene = PackedScene & { free(): void; retake(scene: Uint8Array): boolean };
interface StudioView extends PackedView<Scene> {
  shareLevel(of: StudioView): void;
  /** It has the same limits as `of`, or nearly. */
  agrees?(of: StudioView): boolean;
  /** The light of one unit of the film. */
  unit?(): number;
  setTime(time: number): void;
  setUntil(scene: Scene, pose: Float64Array): void;
  setAim(x: number, y: number): void;
  free(): void;
}

function numbersOf(camera: CameraPose): Float64Array {
  const { eye, target, up = [0, 0, 1], fov, ortho = 0, exposure = 1, focus = 0, opening = 0 } = camera;
  return Float64Array.of(...eye, ...target, ...up, fov, ortho, exposure, focus, opening);
}

/** What the next frame of a video may use of the last one. */
interface Known {
  film: Film;
  camera: Uint32Array;
}

/** The digits of `i` in base `b` behind the point: spread evenly from 0 to 1. */
function spread(i: number, b: number): number {
  let [k, out] = [1, 0];
  for (let n = i; n > 0; n = Math.floor(n / b)) {
    k /= b;
    out += k * (n % b);
  }
  return out;
}

/** Side of the trial picture that tells how bright a scene is. */
const TRIAL = { width: 40, height: 24, samples: 16 };
/**
 * A part of the picture is clean when its tones are this certain, 1 being the whole way from black to white:
 * as on the processor (`render.rs`). Removing the grain evens out several times as much.
 */
const CLEAN = 0.012;
const CLEAN_ALONE = 0.004;
/** The same of swift frames, in samples. */
const SWIFT_REMEMBERED = 24;
/** Places in a pixel that swift frames go through, one after the other. */
const AIMS = 16;
/** Away from the seeds of the frames of a video, a multiple of `AIMS`. */
const ELSEWHERE = 2 ** 24;
/** The number of a grade that is the exposure: light in units of the film. */
const EXPOSURE = 3;
/** Frames whose light is remembered in the next one, about. */
const REMEMBERED = 8;
/** Share of a new frame's exposure and white balance: they follow a moving camera slowly. */
const FOLLOW = 0.15;
/** The numbers of a grade that do (`grade.rs`): both gains, the exposure, how much of a view is taken back. */
const FOLLOWING = [0, 1, 2, 3, 4, 5, 6, 9];

export class Studio {
  readonly card: Card;
  readonly #scene: Scene;
  readonly #tracer: CardTracer<Scene>;
  readonly #developer: Developer<Scene>;
  readonly #module: TraceModule;
  /** The view whose unit of light all others share. */
  #level: StudioView | null = null;
  #film: Film | null = null;
  /** Where the frame before was made. */
  #spare: Film | null = null;
  /** The last frame, while it is there. */
  #before: Known | null = null;
  /** The last frame's exposure and white balance. */
  #grade: Float32Array | null = null;
  #last: Promise<unknown> = Promise.resolve();
  /** What the last scene asked of the kernels: the next one is most likely the same drawing. */
  static #needs = PLAIN;

  private constructor(
    card: Card,
    module: TraceModule,
    scene: Scene,
    t: CardTracer<Scene>,
    d: Developer<Scene>,
  ) {
    this.card = card;
    this.#module = module;
    this.#scene = scene;
    this.#tracer = t;
    this.#developer = d;
  }

  /**
   * Throws `NoCard` when there is none or it is too small, and `Error` for a scene that cannot be read. `tracks`: those
   * of the tour (JSON) when it is for a film in which something moves; `bytes` then have all that does.
   */
  static async open(module: TraceModule, bytes: Uint8Array, card?: Card, tracks = ""): Promise<Studio> {
    const on = card ?? (await openCard());
    const guess = Studio.#needs;
    try {
      // The card's driver compiles while this worker packs the scene, once the orders have left.
      const work = new Work(on, (which, n) => module.kernelSource(which, n.living, n.copies));
      const kernels = Promise.all([CardTracer.compile(work, guess), Developer.compile(work)]);
      kernels.catch(() => undefined);
      await new Promise((resolve) => setTimeout(resolve));
      const room = Math.min(on.maxBinding, on.device.limits.maxBufferSize);
      const { CardScene } = module;
      const scene =
        tracks && CardScene.forFilm ? CardScene.forFilm(bytes, room, tracks) : new CardScene(bytes, room);
      await kernels;
      const needs = { living: scene.living(), copies: scene.copies?.() ?? false };
      Studio.#needs = needs;
      await CardTracer.compile(work, needs, guess);
      let t: CardTracer<Scene> | undefined;
      let d: Developer<Scene> | undefined;
      const fits = await work.fits(() => {
        t = new CardTracer(work, scene);
        d = new Developer(work, scene, module);
      });
      if (!fits || !t || !d) throw new CardLost("the scene does not fit on the graphics card");
      const s = new Studio(on, module, scene, t, d);
      const view = new module.CardView(scene, 0, TRIAL.width, TRIAL.height, true);
      await t.lookAround(view);
      view.free();
      return s;
    } catch (e) {
      on.device.destroy();
      throw e;
    }
  }

  get tally(): Tally {
    return this.#tracer.work.tally;
  }

  /**
   * Take the cameras of another scene that is the same world otherwise: what is on the card, and the light
   * found in it, stay. `false`: it is another world, or the card is gone; open it anew.
   */
  retake(bytes: Uint8Array): Promise<boolean> {
    return this.#turn(async () => this.#tracer.work.lost === null && this.#scene.retake(bytes));
  }

  #view(camera: CardCamera, width: number, height: number, fixed: boolean): StudioView {
    const { CardView } = this.#module;
    if (camera === "active") return new CardView(this.#scene, 0, width, height, fixed);
    if (typeof camera === "number") return new CardView(this.#scene, 3 + camera, width, height, fixed);
    const view = CardView.look(this.#scene, numbersOf(camera), width, height, fixed);
    if (camera.until) view.setUntil(this.#scene, numbersOf(camera.until));
    return view;
  }

  /** The view of a picture, counting light in the unit that the scene's cache has. */
  async #ready(camera: CardCamera, width: number, height: number, fixed: boolean, signal?: AbortSignal) {
    if (!this.#level) {
      const t = this.#tracer;
      const trial = this.#view(camera, TRIAL.width, TRIAL.height, true);
      const film = t.film(TRIAL.width, TRIAL.height);
      const all = { x: 0, y: 0, width: TRIAL.width, height: TRIAL.height };
      t.remember = false;
      try {
        await t.sample(trial, film, all, 99, 0, TRIAL.samples, signal ? { signal } : {});
        trial.setLevel(new Float32Array(await t.work.read(film.light)));
      } finally {
        t.remember = true;
        t.drop(film);
      }
      t.forget();
      this.#level = trial;
    }
    const view = this.#view(camera, width, height, fixed);
    view.shareLevel(this.#level);
    return view;
  }

  /** Put what moves in the film where it is in this frame, and count its light in a unit that fits. */
  async #move(p: PictureSpec, signal?: AbortSignal): Promise<void> {
    if (p.time === undefined || this.#tracer.move(p.time) !== "relit" || !this.#level) return;
    const old = this.#level;
    this.#level = null;
    (await this.#ready(p.camera, p.width, p.height, p.fixedExposure ?? false, signal)).free();
    const now = this.#level as StudioView | null;
    if (now?.agrees?.(old)) {
      now.free();
      this.#level = old;
      return;
    }
    // The frames before are counted in another unit.
    this.#before = null;
    const k = (now?.unit?.() ?? 1) / (old.unit?.() ?? 1);
    if (this.#grade) this.#grade[EXPOSURE] = (this.#grade[EXPOSURE] ?? 0) * k;
    old.free();
  }

  /** Room for a picture; throws `CardLost` when the card has none. */
  async #room(width: number, height: number): Promise<Film> {
    const had = this.#film;
    if (had && had.width === width && had.height === height) return had;
    this.#tracer.drop(had);
    this.#film = null;
    const { maxBinding, device } = this.card;
    const most = Math.min(maxBinding, device.limits.maxBufferSize);
    const side = device.limits.maxTextureDimension2D;
    let film: Film | null = null;
    const fits =
      width * height * 16 <= most &&
      Math.max(width, height) <= side &&
      (await this.#tracer.work.fits(() => {
        film = this.#tracer.film(width, height);
        this.#developer.room(width, height);
      }));
    if (!fits || !film) throw new CardLost(`${width} x ${height} pixels do not fit on the graphics card`);
    this.#film = film;
    return film;
  }

  /** One after the other: they share the card's buffers. */
  #turn<T>(work: () => Promise<T>): Promise<T> {
    const next = this.#last.then(work, work);
    this.#last = next.catch(() => undefined);
    return next;
  }

  /** Make a picture. The texture is on the card until the next picture. */
  picture(p: PictureSpec, watch: PictureWatch = {}): Promise<{ texture: GPUTexture; samples: number }> {
    return this.#turn(async () => {
      const { width, height, samples, seed = 1, denoise = true } = p;
      const { signal, onPart, grade = () => p.grade ?? "", keep = false } = watch;
      this.#before = null;
      const film = await this.#room(width, height);
      const view = await this.#ready(p.camera, width, height, p.fixedExposure ?? false, signal);
      if (p.time !== undefined) view.setTime(p.time);
      const show = async (clean: boolean) => {
        const texture = await this.#developer.develop(view, film, clean, undefined, grade, seed);
        if (keep) await this.#developer.keep();
        return texture;
      };
      try {
        const all = { x: 0, y: 0, width, height };
        const done = await this.#tracer.sample(view, film, all, seed, 0, samples, {
          clean: denoise ? CLEAN : CLEAN_ALONE,
          ...(signal ? { signal } : {}),
          ...(onPart ? { onPart: (share: number, n: number) => onPart(share, n, show) } : {}),
        });
        return { texture: await show(denoise), samples: done };
      } finally {
        view.free();
      }
    });
  }

  /** A frame of a video with few samples. */
  async #swift(
    p: PictureSpec,
    last: Known | null,
    onPart: () => void,
    signal?: AbortSignal,
  ): Promise<GPUTexture | null> {
    const { width, height, samples, seed = 1, camera } = p;
    if (typeof camera !== "object" || camera.ortho) return null;
    const developer = this.#developer;
    if (!(await developer.swiftRoom(width, height))) return null;
    [this.#film, this.#spare] = [this.#spare, this.#film];
    const film = await this.#room(width, height);
    // The rays are those of a camera without a lens that stands still.
    const { focus: _f, opening: _o, until: _u, ...bare } = camera;
    const fixed = p.fixedExposure ?? false;
    const view = await this.#ready(bare, width, height, fixed, signal);
    const lens = this.#view(camera, width, height, fixed);
    try {
      lens.shareLevel(view);
      for (const v of [view, lens]) if (p.time !== undefined) v.setTime(p.time);
      const k = (seed % AIMS) + 1;
      view.setAim(spread(k, 2), spread(k, 3));
      const all = { x: 0, y: 0, width, height };
      const go = (): true => {
        onPart();
        return true;
      };
      await this.#tracer.sample(view, film, all, seed, 0, samples, {
        onPart: go,
        ...(signal ? { signal } : {}),
      });
      const known = last && last.film.width === width && last.film.height === height && last.film !== film;
      if (known) await developer.reuse(view, film, last.film, last.camera, SWIFT_REMEMBERED);
      this.#before = { film, camera: developer.camera(view) };
      const swift = {
        view: lens,
        last: known && last ? last.camera : null,
        moves: camera.until !== undefined,
        blurs: (camera.opening ?? 0) > 0,
      };
      return await developer.develop(
        view,
        film,
        true,
        (g) => this.#follow(g),
        () => p.grade ?? "",
        seed,
        swift,
      );
    } finally {
      view.free();
      lens.free();
    }
  }

  /** The brightness follows the camera without jumps. */
  #follow(grade: Float32Array): void {
    const before = this.#grade;
    for (const i of before ? FOLLOWING : []) {
      const [a, b] = [before?.[i] ?? 0, grade[i] ?? 0];
      grade[i] = a > 0 && b > 0 ? a * (b / a) ** FOLLOW : a + (b - a) * FOLLOW;
    }
    this.#grade = grade.slice(0, 12);
  }

  /**
   * A frame of a video: like `picture`, but what the last frame found of the light on the same surfaces counts
   * here too, and the brightness follows the camera without jumps. `onPart`: the card gave back a piece of the work.
   */
  frame(p: PictureSpec, signal?: AbortSignal, onPart: () => void = () => undefined): Promise<GPUTexture> {
    return this.#turn(async () => {
      const { width, height, samples, seed = 1, denoise = true } = p;
      await this.#move(p, signal);
      // This frame goes where the one before the last was.
      const last = this.#before;
      this.#before = null;
      if (p.swift && denoise) {
        // The first one of a take is made a few times, each time with other rays: the last of them has their help.
        const times = last || p.once ? 1 : timesOf(samples);
        let made: GPUTexture | null = null;
        let before = last;
        for (let k = times - 1; k >= 0; k--) {
          const spec = k === 0 ? p : { ...p, seed: seed + ELSEWHERE + k };
          made = await this.#swift(spec, before, onPart, signal);
          if (made === null) break;
          before = this.#before;
        }
        if (made) return made;
      }
      // A parallel camera, or no room for the frames before: this one has to do on its own.
      const enough = p.swift ? Math.max(ALONE, samples) : samples;
      [this.#film, this.#spare] = [this.#spare, this.#film];
      const film = await this.#room(width, height);
      const view = await this.#ready(p.camera, width, height, p.fixedExposure ?? false, signal);
      if (p.time !== undefined) view.setTime(p.time);
      try {
        const all = { x: 0, y: 0, width, height };
        await this.#tracer.sample(view, film, all, seed, 0, enough, {
          clean: denoise ? CLEAN : CLEAN_ALONE,
          onPart: () => {
            onPart();
            return true;
          },
          ...(signal ? { signal } : {}),
        });
        if (last && last.film.width === width && last.film.height === height && last.film !== film)
          await this.#developer.reuse(view, film, last.film, last.camera, enough * REMEMBERED);
        this.#before = { film, camera: this.#developer.camera(view) };
        const follow = (g: Float32Array) => this.#follow(g);
        return await this.#developer.develop(view, film, denoise, follow, () => p.grade ?? "", seed);
      } finally {
        view.free();
      }
    });
  }

  /**
   * The last picture that kept its light, with another grade: at once, also while the next one gathers light.
   * `null` when there is none, or one is just being developed (it has the grade of the moment then).
   */
  regrade(grade: string, seed = 1): Promise<GPUTexture | null> {
    return this.#developer.regrade(grade, seed);
  }

  /** The light of the last picture that kept it: eight bytes a pixel (`Darkroom`). */
  light(width: number, height: number): Promise<ArrayBuffer> {
    return this.#turn(async () => this.#tracer.work.read(await this.#developer.keep(), width * height * 8));
  }

  /** The same at once, also while more light is gathered; `null` when there is none, or it is just changing. */
  async keptLight(): Promise<{ width: number; height: number; light: ArrayBuffer } | null> {
    const kept = this.#developer.kept();
    if (kept === null) return null;
    const { buffer, width, height } = kept;
    return { width, height, light: await this.#tracer.work.read(buffer, width * height * 8) };
  }

  /** The next frame begins another take: neither its light nor its brightness come from the last one. */
  cut(): void {
    this.#grade = null;
    this.#before = null;
  }

  /** Copy a picture of this studio into a canvas of it (`canvasOf`) or of the page. */
  show(texture: GPUTexture, canvas: GPUCanvasContext): void {
    const to = canvas.getCurrentTexture();
    const e = this.card.device.createCommandEncoder();
    const size = [Math.min(texture.width, to.width), Math.min(texture.height, to.height)];
    e.copyTextureToTexture({ texture }, { texture: to }, size);
    this.card.device.queue.submit([e.finish()]);
  }

  /** Prepare a canvas for `show`. */
  canvas(c: OffscreenCanvas): GPUCanvasContext {
    const context = c.getContext("webgpu") as GPUCanvasContext | null;
    if (!context) throw new CardLost("the browser gives no canvas for the graphics card");
    const { COPY_DST, RENDER } = TextureUse;
    context.configure({
      device: this.card.device,
      format: PICTURE_FORMAT,
      usage: COPY_DST | RENDER,
      alphaMode: "opaque",
    });
    return context;
  }

  close(): void {
    this.#tracer.drop(this.#film);
    this.#tracer.drop(this.#spare);
    this.#developer.dispose();
    this.#tracer.work.dispose();
    this.card.device.destroy();
    this.#level?.free();
    this.#scene.free();
  }
}
