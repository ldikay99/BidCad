// A stand-in engine worker for startup tests, chosen by the query of its URL:
// - `?mode=silent`: never answers (a worker that hangs before the engine can talk);
// - `?mode=slow&ms=N`: reports the `wasm` phase every 50 ms for N ms (a compile on a starved CPU),
//   then says it is ready (it answers no request: the tests only start it);
// - `?mode=busy&ms=N`: starts at once; every request waits N ms while it says what it is making (pictures
//   of a large model on a slow device), and is then answered;
// - `?mode=still&ms=N&adapter=A`: starts at once with the graphics adapter A; every request is answered after
//   N ms without a word (one large picture drawn in software);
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

function ready(): void {
  const message: WorkerMessage = {
    type: "ready",
    protocolVersion: PROTOCOL_VERSION,
    engineVersion: "test",
    testHooks: false,
  };
  scope.postMessage(message);
}

function answerLate(id: number): void {
  const beat =
    mode === "busy"
      ? setInterval(() => scope.postMessage({ type: "loading", loading: null }), 50)
      : undefined;
  setTimeout(
    () => {
      clearInterval(beat);
      scope.postMessage({ type: "response", id, delta: { committed: [] }, ok: { kind: "none" } });
    },
    Number(query.get("ms") ?? 0),
  );
}

scope.onmessage = (e) => {
  if (mode === "silent") return;
  if (mode === "busy" || mode === "still") {
    const { id } = e.data as { id?: number };
    if (id === undefined) {
      ready();
      const adapter = query.get("adapter");
      if (adapter !== null) scope.postMessage({ type: "gpu", state: "ready", adapter });
    } else answerLate(id);
    return;
  }
  report();
  const beat = setInterval(report, 50);
  if (mode === "endless") return;
  setTimeout(
    () => {
      clearInterval(beat);
      ready();
    },
    Number(query.get("ms") ?? 0),
  );
};
