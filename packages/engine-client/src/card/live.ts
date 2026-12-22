// A view of the scene in a canvas that follows the camera and gets better while it rests.
import type { CameraPose, CardCamera, PictureSpec, Studio } from "./studio.ts";
import { Cancelled } from "./work.ts";

export type LiveSpec = Omit<PictureSpec, "camera">;

/** While the camera moves, a picture should not take longer than this, ms. */
const MOVING_MS = 90;
/** Smallest picture then, as a share of the full one. */
const SMALLEST = 0.25;
/** Samples from which the full picture looks better than the small one did. */
const FIRST_SHOWN = 3;

export class LiveView {
  readonly #studio: Studio;
  readonly #canvas: OffscreenCanvas;
  readonly #context: GPUCanvasContext;
  readonly #told: (samples: number, ms: number) => void;
  readonly #failed: (e: unknown) => void;
  #spec: LiveSpec;
  #camera: CardCamera | null = null;
  #abort = new AbortController();
  #changed = false;
  #running = false;
  #closed = false;
  /** Side of the pictures while the camera moves, as a share of the full one. */
  #scale = 0.5;

  constructor(
    studio: Studio,
    canvas: OffscreenCanvas,
    spec: LiveSpec,
    told: (samples: number, ms: number) => void,
    failed: (e: unknown) => void,
  ) {
    this.#studio = studio;
    this.#canvas = canvas;
    this.#context = studio.canvas(canvas);
    this.#spec = spec;
    this.#told = told;
    this.#failed = failed;
  }

  look(camera: CardCamera | CameraPose): void {
    this.#camera = camera;
    this.#change();
  }

  set(spec: Partial<LiveSpec>): void {
    this.#spec = { ...this.#spec, ...spec };
    this.#change();
  }

  close(): void {
    this.#closed = true;
    this.#abort.abort();
  }

  #change(): void {
    this.#changed = true;
    // A small picture under way is shown first, so that a moving camera is seen moving.
    if (this.#running) this.#abort.abort();
    else void this.#run();
  }

  #show(texture: GPUTexture): void {
    // The canvas takes the picture's size; the page stretches it.
    if (this.#canvas.width !== texture.width) this.#canvas.width = texture.width;
    if (this.#canvas.height !== texture.height) this.#canvas.height = texture.height;
    this.#studio.show(texture, this.#context);
  }

  async #run(): Promise<void> {
    this.#running = true;
    try {
      while (this.#changed && !this.#closed && this.#camera !== null) {
        this.#changed = false;
        const camera = this.#camera;
        const { width, height } = this.#spec;
        const from = performance.now();
        const small = {
          width: Math.max(16, Math.round(width * this.#scale)),
          height: Math.max(16, Math.round(height * this.#scale)),
        };
        const quick = await this.#studio.picture({ ...this.#spec, ...small, camera, samples: 1 });
        this.#show(quick.texture);
        const took = performance.now() - from;
        this.#told(0, took);
        this.#scale = Math.max(SMALLEST, Math.min(1, this.#scale * Math.sqrt(MOVING_MS / Math.max(took, 1))));
        if (this.#changed) continue;
        this.#abort = new AbortController();
        try {
          // Better pictures come often at first, then ever more slowly, so that most time goes into light.
          let next = FIRST_SHOWN;
          const best = await this.#studio.picture(
            { ...this.#spec, camera },
            {
              signal: this.#abort.signal,
              onPart: (_, n, show) => {
                if (n < next) return true;
                next = n * 2;
                return (async () => {
                  this.#show(await show(this.#spec.denoise ?? true));
                  this.#told(n, performance.now() - from);
                  return true;
                })();
              },
            },
          );
          this.#show(best.texture);
          this.#told(best.samples, performance.now() - from);
        } catch (e) {
          if (!(e instanceof Cancelled)) throw e;
        }
      }
    } catch (e) {
      this.#closed = true;
      this.#failed(e);
    } finally {
      this.#running = false;
    }
  }
}
