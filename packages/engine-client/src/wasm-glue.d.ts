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
