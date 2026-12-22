// The wasm-bindgen glue `cargo xtask wasm` writes to ../wasm (git-ignored), imported as `#wasm`
// (package.json "imports"). When the build output is present its own declarations are used;
// these keep type checking working without it.
declare module "#wasm" {
  export default function init(options?: { module_or_path: string | URL }): Promise<unknown>;
  export function startWorker(): void;
  /** The export worker's engine (`crates/wasm/src/export_bindings.rs`). */
  export class Exporter {
    constructor();
    registerFont(name: string, aliases: string[], bytes: Uint8Array): unknown;
    open(bytes: Uint8Array, name: string): unknown;
    render(job: unknown): unknown;
    clear(): void;
  }
}

// The path tracer's module (`crates/wasm-render`), loaded by the workers of realistic renders only.
declare module "#wasm-render" {
  export default function init(options?: { module_or_path: string | URL }): Promise<unknown>;
  export class RenderOptions {
    constructor();
    width: number;
    height: number;
    samples: number;
    seed: number;
    interior: boolean;
    exterior: boolean;
    fixedExposure: boolean;
  }
  export class PathTracer {
    constructor(scene: Uint8Array, options: RenderOptions);
    readonly width: number;
    readonly height: number;
    readonly samples: number;
    jobs(): Uint32Array;
    renderTile(x: number, y: number, width: number, height: number, first: number, end: number): Uint8Array;
    merge(part: Uint8Array): void;
    image(denoise: boolean): Uint8ClampedArray;
    clear(): void;
  }
}
