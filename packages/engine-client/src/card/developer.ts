// From light to a picture, on the card: noise removal, white balance, even light, exposure, the curve
// (`shaders/denoise.wgsl`, `shaders/grade.wgsl`). Only a sample of the pixels goes through the processor.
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
  name: "grade", which: 6, entries: ["measure", "develop"],
  uses: [["settings", "uniform"], ["table", RO], ["before", RO], ["guides", RO], ["measured", RW], ["how", RO]],
};
// biome-ignore format: a table
const REUSE: Kernels = {
  name: "reuse", which: 7, entries: ["recall", "take_over"],
  uses: [["settings", "uniform"], ["table", RO], ["film", RW], ["guides", RW], ["lastFilm", RO], ["lastGuides", RO],
    ["before", RW], ["after", RW], ["lastCamera", "uniform"]],
};
/** Distances at which the filter looks, pixels. */
const STEPS = [1, 2, 4, 8, 16];

export class Developer<S extends PackedScene> {
  readonly #work: Work;
  readonly #scene: S;
  #size = "";
  #picture: GPUTexture | null = null;
  /** The card's time for a megapixel, ms, by kernel. */
  readonly #cost = new Map<string, number>();

  /** Compile the kernels: they are the same for every scene. */
  static async compile(work: Work): Promise<void> {
    await Promise.all([work.compile(DENOISE), work.compile(REUSE), work.compile(GRADE, PICTURE_FORMAT)]);
  }

  /** `work` must have the kernels (`compile`) and the scene (`CardTracer`). */
  constructor(work: Work, scene: S) {
    this.#work = work;
    this.#scene = scene;
    work.buffer("how", GRADE_BYTES, BufferUse.STORAGE);
    work.buffer("lastCamera", CAMERA_BYTES, BufferUse.UNIFORM);
  }

  /** Room for pictures of this size. */
  room(width: number, height: number): GPUTexture {
    const size = `${width}x${height}`;
    if (this.#picture && this.#size === size) return this.#picture;
    const { STORAGE, COPY_SRC } = BufferUse;
    for (const b of ["before", "after", "around"]) this.#work.buffer(b, width * height * 16, STORAGE);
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

  /** The picture of a film, on the card until the next is developed. */
  async develop(
    view: PackedView<S>,
    film: Film,
    clean: boolean,
    change?: (grade: Float32Array) => void,
  ): Promise<GPUTexture> {
    const w = this.#work;
    const picture = this.room(film.width, film.height);
    const own = { film: film.light, guides: film.guides };
    const [a, b] = [w.named("before"), w.named("after")];
    const there = w.group("denoise", { ...own, before: a, after: b });
    const back = w.group("denoise", { ...own, before: b, after: a });
    if (clean) {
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
    const group = w.group("grade", { ...own, before: b }, picture.createView());
    const step = Math.max(1, Math.ceil(Math.max(film.width, film.height) / MEASURED));
    const [across, down] = [Math.ceil(film.width / step), Math.ceil(film.height / step)];
    w.write("settings", view.settings(this.#scene, 0, 0, 0, film.width, film.height, step, 0, 0, false, 0));
    await w.piece((p) => w.run(p, group, "measure", [Math.ceil(across / 8), Math.ceil(down / 8)]));
    const measured = new Float32Array(await w.read(w.named("measured"), across * down * 32));
    const numbers = view.grade(measured, step);
    change?.(numbers);
    w.write("how", numbers);
    await this.#over(view, film, [{ kernel: "develop", group }]);
    return picture;
  }

  dispose(): void {
    this.#picture?.destroy();
    this.#picture = null;
  }
}
