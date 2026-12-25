// The engine worker module. The main thread creates it as a same-origin module worker (no blob:
// workers, so a strict CSP only needs `worker-src 'self'` and `script-src 'wasm-unsafe-eval'`).
// It loads the wasm engine (`cargo xtask wasm` output) and hands the message loop to it:
// from then on the Rust side (`startWorker`) answers every request.
//
// Before the engine can talk, this module reports how far startup got with `boot` messages (see
// `BootMessage` in `startup.ts`): the main thread shows the phase and resets its startup deadline on
// each one, so a slow start on a busy machine is told apart from a worker that stopped answering.
//
// The same module is the export worker (`init` with `role: "export"`, see `export.ts`): it loads the
// same wasm (already in the browser's cache) and answers export requests with the engine's `Exporter`
// instead of starting the editing engine, so exports never need a second script or binary.
import init, { Exporter, startWorker } from "#wasm";
import { startExportLoop } from "./exportWorker.ts";
import type { BootMessage, BootPhase } from "./startup.ts";

/** The parts of `DedicatedWorkerGlobalScope` this module uses (no WebWorker lib in this package). */
interface Scope {
  onmessage: ((e: MessageEvent) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
  dispatchEvent(event: Event): boolean;
}

const scope = globalThis as unknown as Scope;
const early: unknown[] = [];
let booting = false;

function report(phase: BootPhase): void {
  const message: BootMessage = { type: "boot", phase, at: performance.now() };
  scope.postMessage(message);
}

interface Init {
  type: "init";
  wasmUrl?: string;
  role?: "engine" | "export";
  /** Memory shared with the page, through which it stops a command that takes long. */
  stop?: SharedArrayBuffer;
}

function isInit(data: unknown): data is Init {
  return typeof data === "object" && data !== null && (data as { type?: unknown }).type === "init";
}

/**
 * How often the worker says it is still fetching and compiling the wasm. Compiling runs off this
 * thread, so the worker stays free to report; on a starved CPU the phase can take tens of seconds, and
 * the heartbeat keeps the client's startup deadline (its longest silence) from firing meanwhile.
 */
const HEARTBEAT_MS = 2_000;

async function boot({ wasmUrl, role, stop }: Init): Promise<void> {
  let heartbeat: ReturnType<typeof setInterval> | undefined;
  try {
    report("wasm");
    heartbeat = setInterval(() => report("wasm"), HEARTBEAT_MS);
    await init({ module_or_path: wasmUrl ?? new URL("../wasm/bidcad_wasm_bg.wasm", import.meta.url).href });
    clearInterval(heartbeat);
    report("engine");
    if (role === "export") {
      // Replaces `onmessage`, posts `ready` and answers what arrived meanwhile.
      startExportLoop(scope, new Exporter(), early.splice(0));
      return;
    }
    // Replaces `onmessage` and posts `ready`.
    startWorker(stop);
    for (const data of early.splice(0)) {
      scope.dispatchEvent(new MessageEvent("message", { data }));
    }
  } catch (e) {
    clearInterval(heartbeat);
    scope.postMessage({ type: "crash", message: `The engine could not start: ${String(e)}` });
  }
}

scope.onmessage = (e: MessageEvent) => {
  if (isInit(e.data)) {
    if (!booting) {
      booting = true;
      void boot(e.data);
    }
    return;
  }
  // Requests sent before the engine is up wait for it.
  early.push(e.data);
};
