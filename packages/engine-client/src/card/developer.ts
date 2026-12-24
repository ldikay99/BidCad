// From light to a picture, on the card: noise removal, white balance, even light, exposure, the curve
// (`shaders/denoise.wgsl`, `shaders/grade.wgsl`). Only a sample of the pixels goes through the processor. What a
// person does with the finished light (`render.grade`) is done from its kept copy (`finisher.ts`).
import { Finisher, type FinishModule } from "./finisher.ts";
import { BufferUse, TextureUse } from "./flags.ts";
import type { Film, PackedScene, PackedView } from "./tracer.ts";
import { type Kernels, PIECE_MS, WAITING, type Work } from "./work.ts";

const RO = "read-only-storage";
const RW = "storage";
/** Pixels measured along the longer side, about. */
const MEASURED = 240;
/** What a grade takes at most, for a square picture: `MOST_ROWS` in `grade.rs`, four numbers each. */
const GRADE_BYTES = (8 + 30 * 30 * 27) * 16;
/** The rows of the settings that tell the camera. */
const CAMERA_BYTES = 4 * 16;
export const PICTURE_FORMAT = "rgba8unorm";

// biome-ignore format: a table
const DENOISE: Kernels = {
  name: "denoise", which: 5, entries: ["split", "calm", "widen", "join", "mend", "plain"],
  uses: [["settings", "uniform"], ["table", RO], ["film", RO], ["guides", RO], ["before", RW], ["after", RW],
    ["around", RW], ["company", RW]],
};
// biome-ignore format: a table
const GRADE: Kernels = {
  name: "grade", which: 6, entries: ["measure", "expose", "develop", "keep"],
  uses: [["settings", "uniform"], ["table", RO], ["before", RO], ["guides", RO], ["measured", RW], ["how", RO],
    ["kept", RW]],
};
// biome-ignore format: a table
const REUSE: Kernels = {
  name: "reuse", which: 7, entries: ["recall", "take_over"],
  uses: [["settings", "uniform"], ["table", RO], ["film", RW], ["guides", RW], ["lastFilm", RO], ["lastGuides", RO],
    ["before", RW], ["after", RW], ["lastCamera", "uniform"]],
};
// biome-ignore format: a table
const SWIFT: Kernels = {
  name: "swift", which: 9,
  entries: ["steady", "hurry", "sweep", "halve", "ahead_of", "even_out", "soften", "blend"],
  uses: [["settings", "uniform"], ["table", RO], ["before", RO], ["guides", RO], ["shown", RO], ["after", RW],
    ["around", RW], ["company", RW], ["lastCamera", "uniform"]],
};
/** Numbers for `grade.wgsl` that leave the light as it is: gains of 1, and a grid without brightness. */
const AS_IT_IS = new Float32Array(16 * 4);
AS_IT_IS.fill(1, 0, 8);
AS_IT_IS.fill(2, 12, 15);
AS_IT_IS.fill(1, 16, 19);
/** Distances at which the filter looks, pixels. */
const STEPS = [1, 2, 4, 8, 16];
/** The same for frames that the ones before help. */
const SWIFT_STEPS = [1, 2, 4, 8];

/** What `develop` does with frames of few samples (`shaders/swift.wgsl`). */
export interface Swift<V> {
  /** The view with its lens and its way. */
  view: V;
  /** The camera of the frame before; `null`: there is none. */
  last: Uint32Array | null;
  moves: boolean;
  blurs: boolean;
}

export class Developer<S extends PackedScene> {
  readonly #work: Work;
  readonly #scene: S;
  #size = "";
  #picture: GPUTexture | null = null;
  readonly #finisher: Finisher;
  /** Keeps the light of the film developed last; `null` when it is kept, or none was developed. */
  #keep: (() => Promise<void>) | null = null;
  /** The light of the film developed last is in the buffer `before`. */
  #kept = false;
  /** Something is being developed: the light and the picture are not to be touched. */
  #busy = false;
  #regrading: Promise<unknown> = Promise.resolve();
  /** The finished light of the last two swift frames, the newest first. */
  #shown: { size: string; buffers: [GPUBuffer, GPUBuffer] } | null = null;
  /** The card's time for a megapixel, ms, by kernel. */
  readonly #cost = new Map<string, number>();

  /** Compile the kernels: they are the same for every scene. */
  static async compile(work: Work): Promise<void> {
    await Promise.all([
      work.compile(DENOISE),
      work.compile(REUSE),
      work.compile(SWIFT),
      work.compile(GRADE, PICTURE_FORMAT),
      Finisher.compile(work),
    ]);
  }

  /** `work` must have the kernels (`compile`) and the scene (`CardTracer`). */
  constructor(work: Work, scene: S, module: FinishModule) {
    this.#work = work;
    this.#scene = scene;
    this.#finisher = new Finisher(work, module);
    work.buffer("how", GRADE_BYTES, BufferUse.STORAGE);
    work.buffer("lastCamera", CAMERA_BYTES, BufferUse.UNIFORM);
  }

  /** Room for pictures of this size. */
  room(width: number, height: number): GPUTexture {
    const size = `${width}x${height}`;
    if (this.#picture && this.#size === size) return this.#picture;
    const { STORAGE, COPY_SRC } = BufferUse;
    // (The light of the finished picture is kept in the first one, and handed over from there.) With room for
    // halves of odd sizes, rounded up.
    const bytes = (width + 1) * (height + 1) * 16;
    this.#work.buffer("before", bytes, STORAGE | COPY_SRC);
    for (const b of ["after", "around"]) this.#work.buffer(b, bytes, STORAGE);
    this.#work.buffer("company", width * height * 4, STORAGE);
    this.#work.buffer("measured", (MEASURED + 2) ** 2 * 4 * 32, STORAGE | COPY_SRC);
    this.#picture?.destroy();
    this.#size = size;
    this.#picture = this.#work.card.device.createTexture({
      size: [width, height],
      format: PICTURE_FORMAT,
      usage: TextureUse.STORAGE | TextureUse.COPY_SRC | TextureUse.TEXTURE,
    });
    return this.#picture;
  }

  /** Room for the light of swift frames; false when the card has none. */
  async swiftRoom(width: number, height: number): Promise<boolean> {
    const size = `${width}x${height}`;
    if (this.#shown?.size === size) return true;
    this.#dropShown();
    const made: GPUBuffer[] = [];
    const make = () =>
      this.#work.card.device.createBuffer({
        label: "shown",
        size: width * height * 16,
        usage: BufferUse.STORAGE,
      });
    const fits = await this.#work.fits(() => {
      made.push(make());
      made.push(make());
    });
    const [a, b] = made;
    if (fits && a && b) {
      this.#shown = { size, buffers: [a, b] };
      return true;
    }
    for (const b of made) b.destroy();
    return false;
  }

  #dropShown(): void {
    for (const b of this.#shown?.buffers ?? []) b.destroy();
    this.#shown = null;
  }

  /** The light in `from` after the frames before, the way of the camera and its lens. */
  async #swiften(film: Film, from: GPUBuffer, s: Swift<PackedView<S>>): Promise<GPUBuffer> {
    const w = this.#work;
    if (!this.#shown) return from;
    const { buffers } = this.#shown;
    const [last, next] = buffers;
    buffers.reverse();
    if (s.last) w.write("lastCamera", s.last);
    const [a, b] = [w.named("before"), w.named("after")];
    const group = (light: GPUBuffer, to: GPUBuffer, shown = last) =>
      w.group("swift", { before: light, guides: film.guides, shown, after: to });
    await this.#over(s.view, film, [{ kernel: "steady", group: group(from, next), step: s.last ? 1 : 0 }]);
    let light = next;
    const small = (n: number) =>
      [Math.ceil(film.width / n / 8), Math.ceil(film.height / n / 8)] as [number, number];
    if (s.moves) {
      const to = s.blurs ? a : b;
      const g = group(light, to);
      await w.piece((p) => w.run(p, g, "hurry", small(16)));
      await this.#over(s.view, film, [{ kernel: "sweep", group: g }]);
      light = to;
    }
    if (s.blurs) {
      const g = group(light, b);
      await w.piece((p) => {
        w.run(p, g, "halve", small(2));
        w.run(p, g, "ahead_of", small(24));
        w.run(p, g, "even_out", small(2));
        w.run(p, g, "soften", small(2));
      });
      await this.#over(s.view, film, [{ kernel: "blend", group: g }]);
      light = b;
    }
    return light;
  }

  /** Run kernels over the whole picture in bands that take the card no longer than a piece may. */
  async #over(
    view: PackedView<S>,
    film: Film,
    passes: { kernel: string; group: GPUBindGroup; step?: number }[],
  ) {
    const w = this.#work;
    const waiting: Promise<void>[] = [];
    try {
      for (const { kernel, group, step = 1 } of passes) {
        for (let y = 0; y < film.height; ) {
          const known = this.#cost.get(kernel);
          const rows = ((known ? PIECE_MS / known : 0.03) * 1e6) / film.width;
          const take = Math.min(film.height - y, Math.max(8, Math.floor(rows / 8) * 8));
          w.write("settings", view.settings(this.#scene, 0, 0, y, film.width, take, step, 0, 0, false, 0));
          const done = w.piece((p) =>
            w.run(p, group, kernel, [Math.ceil(film.width / 8), Math.ceil(take / 8)]),
          );
          waiting.push(
            done.then(({ ms }) => {
              const cost = (ms / (film.width * take)) * 1e6;
              this.#cost.set(kernel, known ? known + (cost - known) * 0.5 : cost);
            }),
          );
          y += take;
          if (waiting.length >= WAITING || known === undefined) await waiting.shift();
        }
      }
      await Promise.all(waiting);
    } finally {
      await Promise.allSettled(waiting);
    }
  }

  /**
   * Count what the last frame found of the light on the same surfaces as up to `most` samples of this one.
   * `camera`: the last frame's (`camera`).
   */
  async reuse(view: PackedView<S>, film: Film, last: Film, camera: Uint32Array, most: number): Promise<void> {
    const w = this.#work;
    this.room(film.width, film.height);
    w.write("lastCamera", camera);
    const group = w.group("reuse", {
      film: film.light,
      guides: film.guides,
      lastFilm: last.light,
      lastGuides: last.guides,
    });
    await this.#over(view, film, [
      { kernel: "recall", group, step: most },
      { kernel: "take_over", group, step: most },
    ]);
  }

  /** The camera of a view, as `reuse` takes it. */
  camera(view: PackedView<S>): Uint32Array {
    const all = view.settings(this.#scene, 0, 0, 0, 1, 1, 0, 1, 0, false, 0);
    return all.slice(0, CAMERA_BYTES / 4);
  }

  /**
   * The picture of a film, on the card until the next is developed. `grade`: what is done with its light
   * (JSON), asked for when the light is there, so that it is the newest.
   */
  async develop(
    view: PackedView<S>,
    film: Film,
    clean: boolean,
    change?: (grade: Float32Array) => void,
    grade: () => string = () => "",
    seed = 0,
    swift?: Swift<PackedView<S>>,
  ): Promise<GPUTexture> {
    this.#busy = true;
    await this.#regrading;
    this.#kept = false;
    this.#finisher.forget();
    try {
      const picture = await this.#develop(view, film, clean, change, swift);
      const recipe = this.#finisher.recipe(grade(), seed);
      if (recipe === null) await this.#plain?.();
      else {
        await this.keep();
        await this.#finisher.finish(this.#work.named("before"), picture, recipe);
      }
      return picture;
    } finally {
      this.#busy = false;
    }
  }

  /** Makes the picture of the film developed last without a grade. */
  #plain: (() => Promise<void>) | null = null;

  /** Keep the light of the film developed last, eight bytes a pixel (`crates/raytrace/src/finish.rs`). */
  async keep(): Promise<GPUBuffer> {
    if (!this.#kept) await this.#keep?.();
    this.#kept = true;
    return this.#work.named("before");
  }

  /** Where the light of the picture developed last is; `null`: it was not kept, or the next is on its way. */
  kept(): { buffer: GPUBuffer; width: number; height: number } | null {
    if (this.#busy || !this.#kept || this.#picture === null) return null;
    const { width, height } = this.#picture;
    return { buffer: this.#work.named("before"), width, height };
  }

  /** The picture developed last with another grade; `null` when there is none, or the next is on its way. */
  async regrade(grade: string, seed = 0): Promise<GPUTexture | null> {
    const picture = this.#picture;
    if (this.#busy || !this.#kept || picture === null) return null;
    // A grade that changes nothing goes the same way here: the light is what is left.
    const recipe = this.#finisher.always(grade, seed);
    const work = this.#regrading.then(() =>
      this.#finisher.finish(this.#work.named("before"), picture, recipe),
    );
    this.#regrading = work.catch(() => undefined);
    await work;
    return picture;
  }

  async #develop(
    view: PackedView<S>,
    film: Film,
    clean: boolean,
    change?: (grade: Float32Array) => void,
    swift?: Swift<PackedView<S>>,
  ): Promise<GPUTexture> {
    const w = this.#work;
    const picture = this.room(film.width, film.height);
    const own = { film: film.light, guides: film.guides };
    const [a, b] = [w.named("before"), w.named("after")];
    const there = w.group("denoise", { ...own, before: a, after: b });
    const back = w.group("denoise", { ...own, before: b, after: a });
    let light = b;
    if (swift) {
      await this.#over(view, film, [
        { kernel: "split", group: there },
        ...SWIFT_STEPS.flatMap((step, i) => {
          const group = i % 2 === 0 ? there : back;
          return [
            { kernel: "calm", group },
            { kernel: "widen", group, step },
          ];
        }),
        { kernel: "join", group: SWIFT_STEPS.length % 2 === 0 ? there : back },
      ]);
      light = SWIFT_STEPS.length % 2 === 0 ? b : a;
    } else if (clean) {
      await this.#over(view, film, [
        { kernel: "split", group: there },
        ...STEPS.flatMap((step, i) => {
          const group = i % 2 === 0 ? there : back;
          return [
            { kernel: "calm", group },
            { kernel: "widen", group, step },
          ];
        }),
        { kernel: "join", group: back },
        { kernel: "mend", group: there },
      ]);
    } else {
      await this.#over(view, film, [{ kernel: "plain", group: there }]);
    }
    const free = light === a ? b : a;
    let group = w.group("grade", { ...own, before: light, kept: free }, picture.createView());
    const step = Math.max(1, Math.ceil(Math.max(film.width, film.height) / MEASURED));
    const [across, down] = [Math.ceil(film.width / step), Math.ceil(film.height / step)];
    w.write("settings", view.settings(this.#scene, 0, 0, 0, film.width, film.height, step, 0, 0, false, 0));
    await w.piece((p) => w.run(p, group, "measure", [Math.ceil(across / 8), Math.ceil(down / 8)]));
    const measured = new Float32Array(await w.read(w.named("measured"), across * down * 32));
    const numbers = view.grade(measured, step);
    change?.(numbers);
    w.write("how", numbers);
    if (swift) {
      // As bright as it will show before edges are mixed: windows are turned down, and what is before them is not.
      await this.#over(view, film, [{ kernel: "expose", group }]);
      light = await this.#swiften(film, free, swift);
      w.write("how", AS_IT_IS);
      group = w.group("grade", { ...own, before: light, kept: light === a ? b : a }, picture.createView());
    }
    this.#plain = () => this.#over(view, film, [{ kernel: "develop", group }]);
    this.#keep = () => this.#over(view, film, [{ kernel: "keep", group }]);
    return picture;
  }

  dispose(): void {
    this.#dropShown();
    this.#finisher.dispose();
    this.#picture?.destroy();
    this.#picture = null;
  }
}
