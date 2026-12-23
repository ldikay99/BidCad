// Pictures from kept light, on the card (`crates/raytrace/src/finish`): what the grade asks for is done in one
// pass over the picture, so a slider answers in the same frame. The maps of the surroundings (the light around
// a pixel, a small picture, the glow) are made once for a light.
import { BufferUse } from "./flags.ts";
import { type Kernels, PIECE_MS, type Work } from "./work.ts";

/** What both wasm modules have for this (`crates/wasm-render/src/finishing.rs`). */
export interface FinishModule {
  finishRecipe(grade: string, seed: number, always: boolean): Uint32Array;
  FinishPlan: new (width: number, height: number) => FinishPlan;
}
interface FinishPlan {
  readonly rows: number;
  shrink(from: number, to: number, held: number): Uint32Array;
  maps(needs: number): Uint32Array;
  finish(from: number, to: number, held: number): Uint32Array;
  free(): void;
}

/** The number of the kernels in `kernelSource`. */
export const FINISH_SOURCE = 8;
export const FINISHED_FORMAT = "rgba8unorm";
const NAMES = ["shrink", "spreads", "blur", "line", "bright", "half", "gather", "finish"];
// biome-ignore format: a table
const FINISH: Kernels = {
  name: "finish", which: FINISH_SOURCE, entries: NAMES,
  uses: [["job", "uniform"], ["kept", "read-only-storage"], ["recipe", "read-only-storage"], ["small", "storage"]],
};
/** Numbers of a step: its kernel, its settings, its groups. */
const STEP = 19;
/** The settings of a step begin at multiples of this many bytes. */
const SLOT = 256;
/** Six rows and a cube of 33 colours a side, in pairs of words. */
const RECIPE_BYTES = (6 * 2 + 33 ** 3) * 8;
const MAPS = [1, 2, 4];

export class Finisher {
  readonly #work: Work;
  readonly #module: FinishModule;
  #size = "";
  #plan: FinishPlan | null = null;
  /** The maps that are there for the light of now; -1: not even the small picture. */
  #made = -1;
  /** The card's time for a megapixel, ms. */
  #cost = 0;

  static compile(work: Work): Promise<void> {
    return work.compile(FINISH, FINISHED_FORMAT);
  }

  constructor(work: Work, module: FinishModule) {
    this.#work = work;
    this.#module = module;
    work.buffer("recipe", RECIPE_BYTES, BufferUse.STORAGE);
    work.buffer("job", SLOT * 32, BufferUse.UNIFORM);
  }

  /** The numbers of a grade (JSON); `null` when it changes nothing. */
  recipe(grade: string, seed: number): Uint32Array | null {
    const words = grade === "" ? null : this.#module.finishRecipe(grade, seed, false);
    return words !== null && words.length > 1 ? words : null;
  }

  /** The same, for one that changes nothing too. */
  always(grade: string, seed: number): Uint32Array {
    return this.#module.finishRecipe(grade, seed, true);
  }

  /** The light changed. */
  forget(): void {
    this.#made = -1;
  }

  /** Room for the maps of a picture of this size. */
  room(width: number, height: number): FinishPlan {
    const size = `${width}x${height}`;
    if (this.#plan !== null && this.#size === size) return this.#plan;
    this.#plan?.free();
    const plan = new this.#module.FinishPlan(width, height);
    this.#work.buffer("small", plan.rows * 16, BufferUse.STORAGE);
    this.#plan = plan;
    this.#size = size;
    this.#made = -1;
    return plan;
  }

  /** Make the picture of the light in `kept` (eight bytes a pixel) into `picture`. */
  async finish(kept: GPUBuffer, picture: GPUTexture, recipe: Uint32Array): Promise<void> {
    const w = this.#work;
    const { width, height } = picture;
    const plan = this.room(width, height);
    const needs = recipe[0] ?? 0;
    const steps: number[][] = [];
    const add = (all: Uint32Array) => {
      for (let i = 0; i + STEP <= all.length; i += STEP) steps.push([...all.subarray(i, i + STEP)]);
    };
    if (needs !== 0) {
      if (this.#made < 0) add(plan.shrink(0, height, 0));
      const had = Math.max(0, this.#made);
      const missing = MAPS.reduce((all, m) => all | ((needs & m) !== 0 && (had & m) === 0 ? m : 0), 0);
      add(plan.maps(missing));
      this.#made = had | missing;
    }
    w.write("recipe", recipe.subarray(1));
    // In bands that take the card no longer than a piece may.
    const rows = this.#cost > 0 ? (PIECE_MS / this.#cost / width) * 1e6 : (2.5 * 1e6) / width;
    const band = Math.max(8, Math.floor(rows / 8) * 8);
    let from = 0;
    while (from < height) {
      const to = Math.min(height, from + band);
      add(plan.finish(from, to, 0));
      const now = steps.splice(0);
      const settings = new Uint32Array((SLOT / 4) * now.length);
      for (const [i, s] of now.entries()) settings.set(s.slice(1, 17), (SLOT / 4) * i);
      w.write("job", settings);
      const view = picture.createView();
      const groups = now.map((_, i) =>
        w.group("finish", { kept, job: { buffer: w.named("job"), offset: SLOT * i, size: 64 } }, view),
      );
      const { ms } = await w.piece((p) => {
        for (const [i, s] of now.entries())
          w.run(p, groups[i] as GPUBindGroup, NAMES[s[0] ?? 0] as string, [s[17] ?? 0, s[18] ?? 0]);
      });
      // (The first band also makes the maps: it says too much rather than too little.)
      if (now.length === 1) this.#cost = (ms / (width * (to - from))) * 1e6;
      from = to;
    }
  }

  dispose(): void {
    this.#plan?.free();
    this.#plan = null;
  }
}
