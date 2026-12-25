// Follows light through the scene with the kernels of `crates/raytrace-gpu` (ADR-0008).
//
// Many paths are followed side by side, in rounds: every path finds its next surface, light is gathered there,
// looks at lamps are answered, and paths that end give their place to the next sample.
import { BufferUse } from "./flags.ts";
import {
  Cancelled,
  CardLost,
  COUNTERS_BYTES,
  type Done,
  type Kernels,
  type Needs,
  PIECE_MS,
  WAITING,
  type Work,
} from "./work.ts";

/** What the wasm module gives (`CardScene`). */
export interface PackedScene {
  counts(): Uint32Array;
  /** It has materials with layers. */
  living(): boolean;
  /** It has forms that are stored once for many objects; an older module has none. */
  copies?(): boolean;
  /**
   * Of a scene for a film: put what moves where it is at a moment (seconds). First 1 when the light is another, then
   * for each part of a buffer that is another: which one, where it begins and how many of the bytes of `takeChanges`
   * go there. Nothing: that cannot be done in place.
   */
  at?(time: number): Uint32Array | undefined;
  takeChanges?(): Uint8Array;
  takeBuffer(which: number): Uint8Array;
}
/** One picture (`CardView`). */
export interface PackedView<S> {
  // biome-ignore format: one line per meaning
  settings(
    scene: S, seed: number,
    x: number, y: number, width: number, height: number,
    from: number, to: number, paths: number, cache: boolean, clean: number,
  ): Uint32Array;
  setLevel(light: Float32Array): void;
  grade(measured: Float32Array, step: number): Float32Array;
}

const PATH_BYTES = 10 * 16;
const LOOK_BYTES = 3 * 16;
export const SETTINGS_BYTES = 23 * 16;
/** Looks one path may ask for in a round: sun, lamp, window. */
const LOOKS = 3;
/** Paths followed at once: at most, and at first, while the card's speed is not known. */
const MAX_PATHS = 1 << 17;
const FIRST_PATHS = 1 << 14;
const MAX_ROUNDS = 32;
/** Before this many samples nobody can tell whether a pixel is clean. */
const SURE_SAMPLES = 16;
/** Cells of the scene whose light is remembered (`shaders/cache.wgsl`). */
const CACHE_CELLS = 1 << 19;
const CELL_BYTES = 5 * 4;
/** What a round costs besides its rays, ms. */
const ROUND_MS = 0.15;

/** A picture being taken, on the card. */
export interface Film {
  width: number;
  height: number;
  light: GPUBuffer;
  guides: GPUBuffer;
  /** Squares of 8 x 8 pixels that need no more samples. */
  settled: GPUBuffer;
}

export interface Region {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Watch {
  signal?: AbortSignal;
  /** Squares whose tones are this certain take no more samples (0, default: all take all). */
  clean?: number;
  /**
   * After every piece of work: the share of the samples begun, and how many every pixel has. The film may be
   * developed as it is. `false` ends the picture with what it has.
   */
  onPart?: (share: number, samples: number) => true | Promise<boolean>;
}

const RO = "read-only-storage";
const RW = "storage";
const WALK: Kernels["uses"] = [
  ["table", RO],
  ["nodes", RO],
  ["tris", RO],
];
const FLOW: Kernels["uses"] = [
  ["paths", RW],
  ["looks", RW],
  ["queue", RW],
  ["counters", RW],
];
// biome-ignore format: a table
const KERNELS: Kernels[] = [
  { name: "cells", which: 0, entries: ["see"], uses: [["settings", "uniform"], ...WALK, ["cells", RW]] },
  { name: "flow", which: 1, entries: ["start", "begin", "settle"], uses: [
    ["settings", "uniform"], ["table", RO], ["paths", RW], ["queue", RW], ["counters", RW],
    ["film", RW], ["guides", RW], ["cache", RW], ["settled", RW]] },
  { name: "trace", which: 2, entries: ["trace", "look"], uses: [["settings", "uniform"], ...WALK, ...FLOW] },
  { name: "shade", which: 3, entries: ["shade"], uses: [
    ["settings", "uniform"], ["table", RO], ["tris", RO], ["skins", RO], ...FLOW, ["cache", RW]] },
  { name: "args", which: 4, entries: ["between", "around", "first"], uses: [["counters", RW], ["args", RW]] },
];

/** The scene on the card, by the numbers that the module has for its parts. */
const BUFFERS = ["table", "nodes", "tris", "skins"];
/** The kernels that know triangles. */
const WALKERS = ["cells", "trace", "shade"];

export class CardTracer<S extends PackedScene> {
  readonly work: Work;
  readonly scene: S;
  /** Keep the light found in the scene for later paths and pictures. */
  remember = true;
  /** The card's time for one path in one round, ms; 0: not known. */
  #cost = 0;
  readonly #groups: { trace: GPUBindGroup; shade: GPUBindGroup; args: GPUBindGroup };

  /** Compile the kernels for scenes with these needs: all, or those that are not the same as for `had`. */
  static async compile(work: Work, needs: Needs, had?: Needs): Promise<void> {
    const differs = (k: Kernels) =>
      !had ||
      (needs.copies !== had.copies && WALKERS.includes(k.name)) ||
      (needs.living !== had.living && k.name === "shade");
    await Promise.all(KERNELS.filter(differs).map((k) => work.compile(k, undefined, needs)));
  }

  /** `work` must have the kernels (`compile`). */
  constructor(work: Work, scene: S) {
    this.scene = scene;
    this.work = work;
    const { STORAGE, UNIFORM, INDIRECT } = BufferUse;
    for (const [i, name] of BUFFERS.entries()) {
      const bytes = scene.takeBuffer(i);
      if (bytes.byteLength > work.card.maxBinding)
        throw new CardLost("the scene does not fit on the graphics card");
      work.buffer(name, bytes.byteLength, STORAGE);
      work.write(name, bytes);
    }
    const n = MAX_PATHS;
    work.buffer("settings", SETTINGS_BYTES, UNIFORM);
    work.buffer("paths", n * PATH_BYTES, STORAGE);
    work.buffer("looks", n * LOOKS * LOOK_BYTES, STORAGE);
    work.buffer("queue", n * 3 * 4, STORAGE);
    work.buffer("args", 3 * 16, STORAGE | INDIRECT);
    work.buffer("cache", CACHE_CELLS * CELL_BYTES, STORAGE);
    this.#groups = { trace: work.group("trace"), shade: work.group("shade"), args: work.group("args") };
  }

  /** Find out which lamps and windows every part of the scene sees. Once per scene. */
  async lookAround(view: PackedView<S>): Promise<void> {
    const w = this.work;
    const [cells = 0, at = 0, rows = 1] = this.scene.counts();
    if (cells === 0) return;
    const most = 8192;
    const { STORAGE, COPY_SRC } = BufferUse;
    const out = w.buffer("cells", most * rows * 16, STORAGE | COPY_SRC);
    const group = w.group("cells");
    let take = 64;
    for (let i = 0; i < cells; ) {
      const n = Math.min(take, cells - i);
      w.write("settings", view.settings(this.scene, 0, i, i + n, 1, 1, 0, 1, 0, false, 0));
      const { ms } = await w.piece(
        (p) => w.run(p, group, "see", Math.ceil(n / 64)),
        (e) => e.copyBufferToBuffer(out, 0, w.named("table"), (at + i * rows) * 16, n * rows * 16),
      );
      i += n;
      const fits = take * Math.min(2, PIECE_MS / Math.max(ms, 0.1));
      take = Math.max(64, Math.min(most, Math.floor(fits / 64) * 64));
    }
    w.drop("cells");
  }

  /** Put what moves where the film has it at a moment. */
  move(time: number): "still" | "moved" | "relit" {
    const { at, takeChanges } = this.scene;
    if (!at || !takeChanges) return "still";
    const told = at.call(this.scene, time);
    if (!told) throw new CardLost("the light of the film cannot be changed on the graphics card");
    if (told.length < 4) return "still";
    const bytes = takeChanges.call(this.scene);
    let from = 0;
    for (let i = 1; i + 2 < told.length; i += 3) {
      const [which = 0, to = 0, size = 0] = told.subarray(i, i + 3);
      this.work.write(BUFFERS[which] ?? "table", bytes.subarray(from, from + size), to);
      from += size;
    }
    this.forget();
    return told[0] === 1 ? "relit" : "moved";
  }

  /** Forget the light: the scene, its light or the unit of the film are others. */
  forget(): void {
    const e = this.work.card.device.createCommandEncoder();
    e.clearBuffer(this.work.named("cache"));
    this.work.card.device.queue.submit([e.finish()]);
  }

  #clear(film: Film): void {
    const e = this.work.card.device.createCommandEncoder();
    e.clearBuffer(film.light);
    e.clearBuffer(film.guides);
    e.clearBuffer(film.settled);
    this.work.card.device.queue.submit([e.finish()]);
  }

  film(width: number, height: number): Film {
    const usage = BufferUse.STORAGE | BufferUse.COPY_SRC | BufferUse.COPY_DST;
    const make = (label: string, size: number) => this.work.card.device.createBuffer({ label, size, usage });
    const pixels = width * height * 16;
    const squares = Math.max(16, Math.ceil(width / 8) * Math.ceil(height / 8) * 4);
    return {
      width,
      height,
      light: make("film", pixels),
      guides: make("guides", pixels),
      settled: make("settled", squares),
    };
  }

  /** Give back the room of a picture. */
  drop(film: Film | null): void {
    film?.light.destroy();
    film?.guides.destroy();
    film?.settled.destroy();
  }

  /**
   * Take samples `from` to `to` (not included) of every pixel of a region. Samples from 0 start the picture
   * anew; later ones are added to it.
   */
  async sample(
    view: PackedView<S>,
    film: Film,
    region: Region,
    seed: number,
    from: number,
    to: number,
    watch: Watch = {},
  ): Promise<number> {
    const w = this.work;
    const g = this.#groups;
    const { signal, onPart, clean = 0 } = watch;
    const flow = w.group("flow", { film: film.light, guides: film.guides, settled: film.settled });
    const { x, y, width, height } = region;
    const pixels = Math.ceil(width / 8) * Math.ceil(height / 8) * 64;
    // Two paths of one pixel that end together would lose one of them, so not all pixels are at work at once.
    const share = to - from > 1 ? 4 : 1;
    const most = Math.min(MAX_PATHS, Math.max(64, Math.floor(pixels / share / 64) * 64));
    const squares = Math.ceil(pixels / 64 / 64);
    let end = to;
    const settings = () =>
      w.write(
        "settings",
        view.settings(this.scene, seed, x, y, width, height, from, end, MAX_PATHS, this.remember, clean),
      );
    if (from === 0) this.#clear(film);
    settings();
    w.write("counters", new Uint32Array(COUNTERS_BYTES / 4));
    /** Paths that have been given a place, and those that still have one. */
    let [places, alive] = [0, 0];
    let [rays, looks, begun] = [0, 0, 0];
    /** Samples of every pixel before the next look at what is clean; `due`: it is time. */
    let [sure, due] = [SURE_SAMPLES, false];
    const send = (): Promise<Done> => {
      // As many paths as a piece can take a round of: cards work best when full. More join as the card
      // proves faster, while there are pixels to begin.
      const fits = this.#cost > 0 ? PIECE_MS / this.#cost : FIRST_PATHS;
      const want = Math.min(most, Math.max(FIRST_PATHS, Math.floor(fits / 8192) * 8192));
      const more = begun < pixels * (end - from) ? Math.max(0, want - places) : 0;
      places += more;
      alive += more;
      const rounds = this.#cost > 0 ? PIECE_MS / (alive * this.#cost + ROUND_MS) : 1;
      const settle = due;
      due = false;
      return w.piece((p) => {
        if (settle) w.run(p, flow, "settle", squares);
        if (more > 0) {
          w.run(p, flow, "start", more / 64);
          w.run(p, g.args, "first", 1);
        }
        for (let i = 0; i < Math.max(1, Math.min(MAX_ROUNDS, Math.floor(rounds))); i++) {
          w.run(p, g.trace, "trace", { at: 0 });
          w.run(p, g.shade, "shade", { at: 0 });
          w.run(p, g.args, "between", 1);
          w.run(p, g.trace, "look", { at: 1 });
          w.run(p, flow, "begin", { at: 2 });
          w.run(p, g.args, "around", 1);
        }
      });
    };
    const waiting: Promise<Done>[] = [];
    try {
      do {
        if (signal?.aborted) throw new Cancelled("cancelled");
        while (waiting.length < WAITING) waiting.push(send());
        const before = places;
        const { counters, ms } = await (waiting.shift() as Promise<Done>);
        const [, , , left = 0, , taken = 0, r = 0, l = 0] = counters;
        if (r > rays) {
          const cost = ms / (r - rays);
          // Few paths cost more each: only full rounds tell the card's speed.
          if (this.#cost === 0) this.#cost = cost;
          else if (r - rays > before / 2) this.#cost += (cost - this.#cost) * 0.4;
        }
        w.tally.rays += r - rays;
        w.tally.looks += l - looks;
        [alive, rays, looks, begun] = [left, r, l, taken];
        // The samples that every pixel has: those whose turn is over, but for the paths still under way.
        const whole = Math.max(0, Math.floor((begun - 2 * alive) / pixels));
        if (clean > 0 && from + whole >= sure) [sure, due] = [from + whole + SURE_SAMPLES / 2, true];
        if (!onPart || end < to) continue;
        const part = Math.min(1, begun / (pixels * (to - from)));
        const then = onPart(part, from + whole);
        if (then === true) continue;
        if (!(await then)) {
          // No more pixels are given out; what is under way is still taken in.
          end = from + Math.min(to - from, Math.ceil(begun / pixels));
        }
        // Whoever looked at the picture used the settings for it.
        settings();
      } while (alive > 0);
    } finally {
      // What is under way ends before anything else begins.
      await Promise.allSettled(waiting);
    }
    return end;
  }
}
