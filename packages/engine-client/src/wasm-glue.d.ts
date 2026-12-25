// The wasm-bindgen glue `cargo xtask wasm` writes to ../wasm (git-ignored), imported as `#wasm`
// (package.json "imports"). When the build output is present its own declarations are used;
// these keep type checking working without it.
declare module "#wasm" {
  export default function init(options?: { module_or_path: string | URL }): Promise<unknown>;
  export function startWorker(stop?: SharedArrayBuffer | null): void;
  /** The export worker's engine (`crates/wasm/src/export_bindings.rs`). */
  export class Exporter {
    constructor();
    registerFont(name: string, aliases: string[], bytes: Uint8Array): unknown;
    open(bytes: Uint8Array, name: string): unknown;
    render(job: unknown): unknown;
    clear(): void;
  }
  /** The 3D view drawn for a video (`crates/wasm/src/film.rs`). */
  export class Film {
    private constructor();
    static open(
      canvas: OffscreenCanvas,
      scene: Uint8Array,
      look: unknown,
      width: number,
      height: number,
      gpu: string,
    ): Promise<Film>;
    readonly drawnWith: string;
    place(pose: Float64Array, until: Float64Array, seconds: number): void;
    draw(): boolean;
    free(): void;
  }
}

// The path tracer's module (`crates/wasm-render`), loaded by the workers of realistic renders only.
declare module "#wasm-render" {
  export default function init(options?: {
    module_or_path: string | URL | WebAssembly.Module;
  }): Promise<unknown>;
  /** Memory of the page that the module reads and writes piece by piece. */
  export interface Shared {
    read(at: number, into: Uint8Array): boolean;
    write(at: number, bytes: Uint8Array): void;
  }
  export class RenderOptions {
    constructor();
    width: number;
    height: number;
    samples: number;
    seed: number;
    interior: boolean;
    exterior: boolean;
    fixedExposure: boolean;
    denoise: boolean;
  }
  export class PreparedScene {
    constructor(scene: Uint8Array, options: RenderOptions, listener: { progress(share: number): void });
    readonly length: number;
    write(to: Shared): void;
    free(): void;
  }
  export class PathTracer {
    constructor(scene: Shared, options: RenderOptions);
    remember(light: Uint8Array): void;
    forget(): void;
    work(task: Uint8Array): Uint8Array;
  }
  export class PictureMaker {
    constructor(scene: Shared, options: RenderOptions);
    readonly width: number;
    readonly height: number;
    /** The finished share of the work. */
    readonly progress: number;
    /** The round only removes noise. */
    readonly last: boolean;
    nextRound(): number;
    lastRound(): number;
    task(i: number): Uint8Array;
    share(i: number): number;
    brings(i: number): number;
    light(): Uint8Array | undefined;
    merge(part: Uint8Array): void;
    image(denoise: boolean): Pixels;
    /** The light of the picture so far, eight bytes a pixel, for a `Darkroom`. */
    kept(denoise: boolean): Uint8Array;
    /** What is done with it, as JSON. */
    setGrade(grade: string): void;
  }
  /** Pictures of one kept light with any grade (JSON). */
  export class Darkroom {
    constructor(width: number, height: number, light: Uint8Array);
    readonly width: number;
    readonly height: number;
    smaller(side: number): Darkroom;
    /** For a transparent background: edges without the sky that shone through them. */
    cutOut(): Darkroom;
    picture(grade: string, seed: number): Uint8ClampedArray;
    deep(grade: string, seed: number): Uint16Array;
    automatic(grade: string): string;
    free(): void;
  }
  export function finishSource(): string;
  export function finishRecipe(grade: string, seed: number, always: boolean): Uint32Array;
  export class FinishPlan {
    constructor(width: number, height: number);
    readonly rows: number;
    shrink(from: number, to: number, held: number): Uint32Array;
    maps(needs: number): Uint32Array;
    finish(from: number, to: number, held: number): Uint32Array;
    free(): void;
  }
  export class Pixels {
    readonly width: number;
    readonly height: number;
    take(): Uint8ClampedArray;
    free(): void;
  }
  /** A square picture of a material, given as JSON, on a "ball" or a "wall". */
  export function materialPicture(material: string, shape: string, side: number, time: number): Pixels;
  export class SpeedTest {
    constructor();
    step(): number;
  }
}
