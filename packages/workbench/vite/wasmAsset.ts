import type { Plugin } from "vite";

/** `new URL("….wasm", import.meta.url)` with a literal path. */
const WASM_URL = /(new\s+URL\(\s*)(["'])([^"'`]+\.wasm)\2/g;

/**
 * Library builds inline every asset as a data URL, which would put the wasm modules (the engine's has
 * megabytes) into their workers as base64, twice. This marks the wasm URLs `?no-inline`, so the library ships the wasm as
 * its own file next to the worker module (both same-origin files: no `data:` or `blob:` needed by the
 * host's Content-Security-Policy). Used by the library build only (its worker build included).
 */
export function wasmAsFile(): Plugin {
  return {
    name: "bidcad:wasm-as-file",
    enforce: "pre",
    transform(code, id) {
      if (
        !/engine-client[\\/](src[\\/](worker|renderWorker)\.ts|wasm[\\/]bidcad_wasm(_render)?\.js)$/.test(
          id.split("?")[0] ?? "",
        )
      )
        return null;
      if (!WASM_URL.test(code)) return null;
      WASM_URL.lastIndex = 0;
      return { code: code.replace(WASM_URL, "$1$2$3?no-inline$2"), map: null };
    },
  };
}
