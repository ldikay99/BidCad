// The engine worker module. The main thread creates it as a same-origin module worker (no blob:
// workers, so a strict CSP only needs `worker-src 'self'` and `script-src 'wasm-unsafe-eval'`).
// It loads the wasm engine (`cargo xtask wasm` output) and hands the message loop to it:
// from then on the Rust side (`startWorker`) answers every request.
import init, { startWorker } from "#wasm";

/** The parts of `DedicatedWorkerGlobalScope` this module uses (no WebWorker lib in this package). */
interface Scope {
  onmessage: ((e: MessageEvent) => void) | null;
  postMessage(message: unknown): void;
  dispatchEvent(event: Event): boolean;
}

const scope = globalThis as unknown as Scope;
const early: unknown[] = [];
let booting = false;

function isInit(data: unknown): data is { type: "init"; wasmUrl?: string } {
  return typeof data === "object" && data !== null && (data as { type?: unknown }).type === "init";
}

async function boot(wasmUrl: string | undefined): Promise<void> {
  try {
    await init({ module_or_path: wasmUrl ?? new URL("../wasm/bidcad_wasm_bg.wasm", import.meta.url).href });
    // Replaces `onmessage` and posts `ready`.
    startWorker();
    for (const data of early.splice(0)) {
      scope.dispatchEvent(new MessageEvent("message", { data }));
    }
  } catch (e) {
    scope.postMessage({ type: "crash", message: `The engine could not start: ${String(e)}` });
  }
}

scope.onmessage = (e: MessageEvent) => {
  if (isInit(e.data)) {
    if (!booting) {
      booting = true;
      void boot(e.data.wasmUrl);
    }
    return;
  }
  // Requests sent before the engine is up wait for it.
  early.push(e.data);
};
