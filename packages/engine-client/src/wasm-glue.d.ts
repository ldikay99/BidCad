// The wasm-bindgen glue `cargo xtask wasm` writes to ../wasm (git-ignored), imported as `#wasm`
// (package.json "imports"). When the build output is present its own declarations are used;
// these keep type checking working without it.
declare module "#wasm" {
  export default function init(options?: { module_or_path: string | URL }): Promise<unknown>;
  export function startWorker(): void;
}
