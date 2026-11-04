// A stand-in engine worker for startup tests, chosen by the query of its URL:
// - `?mode=silent`: never answers (a worker that hangs before the engine can talk);
// - `?mode=slow&ms=N`: reports the `wasm` phase every 100 ms for N ms (a compile on a starved CPU),
//   then says it is ready (it answers no request: the tests only start it);
// - `?mode=endless`: reports the `wasm` phase forever (a start that progresses but never ends).
import { PROTOCOL_VERSION, type WorkerMessage } from "@bidcad/protocol";
import type { BootMessage } from "../../src/startup.ts";

interface Scope {
  onmessage: ((e: MessageEvent) => void) | null;
  postMessage(message: unknown): void;
  location: { search: string };
}

const scope = globalThis as unknown as Scope;
const query = new URLSearchParams(scope.location.search);
const mode = query.get("mode") ?? "silent";

function report(): void {
  const message: BootMessage = { type: "boot", phase: "wasm", at: performance.now() };
  scope.postMessage(message);
}

scope.onmessage = () => {
  if (mode === "silent") return;
  report();
  const beat = setInterval(report, 100);
  if (mode === "endless") return;
  setTimeout(
    () => {
      clearInterval(beat);
      const ready: WorkerMessage = {
        type: "ready",
        protocolVersion: PROTOCOL_VERSION,
        engineVersion: "test",
        testHooks: false,
      };
      scope.postMessage(ready);
    },
    Number(query.get("ms") ?? 0),
  );
};
