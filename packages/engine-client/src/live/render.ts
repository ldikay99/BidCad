// The 3D view as a realistic picture: traced while the camera rests, handed to the engine's worker, which draws
// it under the selection in place of the model, and thrown away as soon as anything it shows changes. The
// graphics card does it; without one the processor makes a smaller one.
import type { Camera3dInfo } from "@bidcad/protocol";
import type { CardShelf } from "../card/render.ts";
import { type CardStage, type CardStageOptions, type CardTask, CardUnavailable } from "../card/stage.ts";
import type { CameraPose } from "../card/studio.ts";
import type { EngineClient } from "../client.ts";
import { Darkroom, type DarkroomOptions } from "../darkroom/darkroom.ts";
import { type ProcessorJob, type Render3dResult, type RenderSource, render3d } from "../render3d.ts";

/** What is asked of the engine. */
export type LiveEngine = RenderSource & Pick<EngineClient, "onCamera3d" | "showPicture">;

export interface LiveRenderState {
  /**
   * `waiting`: for the camera to rest. `preparing`: the scene goes to the card. `refining`: there is more light to
   * gather. `done`: it is as good as it gets, and nothing works any more. `failed`: neither can do it.
   */
  phase: "off" | "waiting" | "preparing" | "refining" | "done" | "failed";
  /** Samples of the picture shown, of `limit`; 0 while the drawn view shows. */
  samples: number;
  limit: number;
  on: "card" | "processor";
  /** Why it is not the card, or not at all. */
  why: string;
}

export interface LiveRenderOptions {
  /** Where the scene on the card is kept, shared with whoever makes other pictures of it. */
  shelf: CardShelf;
  card?: CardStageOptions;
  /** The processor's renderer (tests). */
  render?: typeof render3d;
  darkroom?: DarkroomOptions;
  /** Samples at which it stops: on the card and on the processor. */
  limits?: { card: number; processor: number };
  /** How long the camera rests first, ms. */
  restMs?: { card: number; processor: number };
}

const LIMITS = { card: 256, processor: 48 };
const REST_MS = { card: 120, processor: 700 };
/** The first picture shown has this many samples: fewer look worse than the drawn view. */
const FIRST_SAMPLES = 2;
/** Pictures come often at first and then more seldom, so that most of the time goes into light. */
const FIRST_EVERY_MS = 250;
const SLOWER = 1.6;
/** Longest side of the processor's pictures, pixels. */
const PROCESSOR_SIDE = 720;
/** Failures of the card in a row after which the processor takes over. */
const CARD_TRIES = 2;
const RETRY_MS = 1500;
const OFF: LiveRenderState = { phase: "off", samples: 0, limit: 0, on: "card", why: "" };

/** The camera of the view for the path tracer, in metres. `metres`: per drawing unit. */
export function poseOf(c: Camera3dInfo, metres: number): CameraPose {
  const at = (p: { x: number; y: number; z: number }, k: number): [number, number, number] => [
    p.x * k,
    p.y * k,
    p.z * k,
  ];
  // The angle of view is across the larger side of the canvas.
  const across = Math.tan(c.fov / 2) * Math.min(1, c.width / Math.max(c.height, 1));
  return {
    eye: at(c.eye, metres),
    target: at(c.target, metres),
    up: at(c.up, 1),
    fov: 2 * Math.atan(across),
    ortho: c.parallel ? 2 * across * c.distance * metres : 0,
  };
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export class LiveRender {
  readonly #engine: LiveEngine;
  readonly #options: LiveRenderOptions;
  readonly #listeners = new Set<(s: LiveRenderState) => void>();
  readonly #off: Array<() => void>;
  #state = OFF;
  #wanted = false;
  #metres = 1;
  #whole = true;
  #camera: Camera3dInfo | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  /** Goes up with everything that makes the picture on its way worthless. */
  #run = 0;
  #stage: CardStage | null = null;
  /** The scene on the stage: `Camera3dInfo.scene`. */
  #loaded: number | null = null;
  #task: CardTask<unknown> | null = null;
  #job: ProcessorJob | null = null;
  /** The light of the processor's finished picture. */
  #light: { room: Darkroom; picture: number; width: number; height: number; light: ArrayBuffer } | null =
    null;
  #tried: string | null = null;
  #failures = 0;
  /** The card is given to another picture for a while. */
  #lending = false;
  /** Whatever uses the card has ended when this settles. */
  #busy: Promise<void> = Promise.resolve();

  constructor(engine: LiveEngine, options: LiveRenderOptions) {
    this.#engine = engine;
    this.#options = options;
    this.#off = [engine.onCamera3d((c) => this.look(c)), options.shelf.onWanted(() => this.#lend())];
  }

  get state(): LiveRenderState {
    return this.#state;
  }

  onState(l: (s: LiveRenderState) => void): () => void {
    this.#listeners.add(l);
    return () => this.#listeners.delete(l);
  }

  /**
   * Whether the view should be a traced picture. `metres`: of a drawing unit. `whole`: nothing of
   * the model is still being made. When it should not any more, the card goes back to its shelf, which frees it after a while.
   */
  want(wanted: boolean, metres = 1, whole = true): void {
    if (wanted === this.#wanted && metres === this.#metres && whole === this.#whole) return;
    this.#wanted = wanted;
    this.#metres = metres;
    this.#whole = whole;
    if (wanted) this.#restart();
    else {
      this.#halt();
      this.#release();
      this.#set(OFF);
    }
  }

  close(): void {
    this.want(false);
    for (const off of this.#off) off();
    this.#listeners.clear();
  }

  /** The camera of the view: the engine tells of every change, this is for the one before. */
  look(c: Camera3dInfo): void {
    const was = this.#camera;
    const same = was?.turn === c.turn && was.moving === c.moving;
    this.#camera = c;
    // The engine has already thrown away a picture of what was there before.
    if (!same && this.#wanted) this.#restart();
    else if (this.#wanted && this.#tried === null && was?.grade !== c.grade) this.#regrade(c);
  }

  /**
   * Show the picture with another grade (JSON; empty: none) than the drawing has, while somebody tries one;
   * `null`: that of the drawing again. It answers in the same frame.
   */
  tryGrade(grade: string | null): void {
    const was = this.#grade;
    this.#tried = grade;
    if (this.#wanted && this.#camera !== null && was !== this.#grade) this.#regrade(this.#camera);
  }

  get #grade(): string {
    return this.#tried ?? this.#camera?.grade ?? "";
  }

  /** The light of the picture as it is now, for a `Darkroom`; `null` when there is none yet. */
  async light(): Promise<{ width: number; height: number; light: ArrayBuffer } | null> {
    if (this.#state.on === "card") return (await this.#stage?.light()) ?? null;
    const l = this.#light;
    return l === null ? null : { width: l.width, height: l.height, light: l.light.slice(0) };
  }

  /** The same light with other colours: nothing is traced again. */
  #regrade(c: Camera3dInfo): void {
    const grade = this.#grade;
    this.#job?.setGrade(grade);
    if (this.#state.on === "card") this.#stage?.grade(grade);
    else if (this.#light !== null) {
      const run = this.#run;
      const { room, picture } = this.#light;
      room.show(picture, grade).then(
        (image) => image && this.#show(run, c, image, this.#state.samples),
        () => undefined,
      );
    }
  }

  #set(s: LiveRenderState): void {
    const was = this.#state;
    this.#state = s;
    if ((Object.keys(s) as (keyof LiveRenderState)[]).every((k) => s[k] === was[k])) return;
    for (const l of [...this.#listeners]) l(s);
  }

  #patch(s: Partial<LiveRenderState>): void {
    this.#set({ ...this.#state, ...s });
  }

  /** End what is being made. */
  #halt(): void {
    this.#run += 1;
    if (this.#timer !== null) clearTimeout(this.#timer);
    this.#timer = null;
    this.#task?.cancel();
    this.#task = null;
    this.#job?.cancel();
    this.#job = null;
    this.#light?.room.close();
    this.#light = null;
  }

  #restart(after?: number): void {
    this.#halt();
    const on = this.#failures < CARD_TRIES ? "card" : "processor";
    const limit = (this.#options.limits ?? LIMITS)[on];
    this.#set({ phase: "waiting", samples: 0, limit, on, why: on === "card" ? "" : this.#state.why });
    const c = this.#camera;
    if (c === null || !this.#whole || c.moving || c.width < 2 || c.height < 2) return;
    const run = this.#run;
    this.#timer = setTimeout(
      () => {
        this.#timer = null;
        const work = on === "card" ? this.#onCard(run, c) : this.#onProcessor(run, c);
        void work.catch((e: unknown) => this.#failed(run, on, e));
      },
      after ?? (this.#options.restMs ?? REST_MS)[on],
    );
  }

  #failed(run: number, on: "card" | "processor", e: unknown): void {
    if (on === "card" && this.#stage?.alive === false) this.#release();
    if (run !== this.#run) return;
    if (on === "processor") {
      this.#patch({ phase: "failed", why: message(e) });
      return;
    }
    // Only the card can be at fault: what is wrong with the model is wrong for the processor, too.
    this.#failures = e instanceof CardUnavailable ? this.#failures + 1 : CARD_TRIES;
    this.#patch({ why: message(e) });
    this.#restart(this.#failures < CARD_TRIES ? RETRY_MS : undefined);
  }

  /** One after the other: a scene is not loaded while another one is on its way to the card. */
  #alone(work: () => Promise<void>): Promise<void> {
    const mine = this.#busy.then(work);
    this.#busy = mine.catch(() => undefined);
    return mine;
  }

  async #onCard(run: number, c: Camera3dInfo): Promise<void> {
    if (this.#stage === null || !this.#stage.alive || this.#loaded !== c.scene) {
      this.#patch({ phase: "preparing" });
      await this.#alone(() => this.#prepare(run, c));
    }
    const stage = this.#stage;
    if (run !== this.#run || stage === null) return;
    const { width, height } = c;
    const show = (image: ImageBitmap, samples: number) => this.#show(run, c, image, samples);
    this.#patch({ phase: "refining" });
    const task = stage.picture(
      {
        camera: poseOf(c, this.#metres),
        width,
        height,
        samples: this.#state.limit,
        grade: this.#grade,
      },
      {
        onPreview: show,
        keep: true,
        onGraded: (image) => this.#show(run, c, image, this.#state.samples),
        previewSize: Math.max(width, height),
        previewEveryMs: FIRST_EVERY_MS,
        previewFrom: FIRST_SAMPLES,
        previewSlower: SLOWER,
      },
    );
    this.#task = task;
    let last: { image: ImageBitmap; samples: number };
    try {
      last = await task.result;
    } catch (e) {
      // Ended here, or by whoever wanted the card.
      if (run !== this.#run) return;
      throw e;
    }
    show(last.image, last.samples);
    if (run !== this.#run) return;
    this.#task = null;
    this.#failures = 0;
    this.#patch({ phase: "done" });
  }

  async #prepare(run: number, c: Camera3dInfo): Promise<void> {
    if (run !== this.#run) return;
    if (this.#stage?.alive === false) this.#release();
    if (this.#stage !== null && this.#loaded === c.scene) return;
    // Another picture may have the card: the scene is asked for when it is free.
    if (this.#stage === null) await this.#options.shelf.free();
    if (run !== this.#run) return;
    const { bytes } = await this.#engine.ext("view3d.scene", { hidden: true });
    if (run !== this.#run) return;
    if (!bytes) throw new Error("The engine sent no scene.");
    this.#loaded = null;
    if (this.#stage !== null) await this.#stage.load(bytes);
    else this.#stage = await this.#options.shelf.take(bytes, this.#options.card);
    this.#loaded = c.scene;
    if (!this.#wanted || this.#lending) this.#release();
  }

  async #onProcessor(run: number, c: Camera3dInfo): Promise<void> {
    const k = Math.min(1, PROCESSOR_SIDE / Math.max(c.width, c.height));
    this.#patch({ phase: "preparing" });
    const job = (this.#options.render ?? render3d)(this.#engine, {
      width: Math.max(1, Math.round(c.width * k)),
      height: Math.max(1, Math.round(c.height * k)),
      samples: this.#state.limit,
      grade: this.#grade,
      light: true,
      previewSize: PROCESSOR_SIDE,
      previewEveryMs: 1000,
    });
    this.#job = job;
    job.onPreview(({ image, samples }) => {
      // The sketch without a sample is worse than the drawn view.
      if (samples < 1) image.close();
      else {
        this.#show(run, c, image, samples);
        if (run === this.#run) this.#patch({ phase: "refining" });
      }
    });
    let last: Render3dResult;
    try {
      last = await job.result;
    } catch (e) {
      if (run !== this.#run) return;
      throw e;
    }
    if (last.image) this.#show(run, c, last.image, last.samples);
    if (run !== this.#run) return;
    this.#job = null;
    this.#patch({ phase: "done" });
    const { width, height, light } = last;
    // (What the view shows is never so large that it is made in parts.)
    if (!(light instanceof ArrayBuffer)) return;
    const room = new Darkroom(this.#options.darkroom);
    this.#light = { room, picture: room.open(width, height, light.slice(0)), width, height, light };
    if (this.#grade !== last.grade) this.#regrade(c);
  }

  #show(run: number, c: Camera3dInfo, image: ImageBitmap, samples: number): void {
    if (run !== this.#run) {
      image.close();
      return;
    }
    // The engine closes a picture of anything but what it shows now.
    this.#engine.showPicture(image, c.turn);
    this.#patch({ samples });
  }

  /** Another picture needs the card. */
  #lend(): void {
    if (this.#stage === null && !this.#wanted) return;
    this.#lending = true;
    this.#halt();
    void this.#busy.then(() => {
      this.#release();
      this.#lending = false;
      // It waits for its turn behind the other one.
      if (this.#wanted) this.#restart();
    });
  }

  #release(): void {
    const stage = this.#stage;
    this.#stage = null;
    this.#loaded = null;
    if (stage !== null) this.#options.shelf.give(stage);
  }
}
