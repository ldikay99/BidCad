// Engine startup: the phases it reports, its deadline on a slow (starved) machine, and what follows a
// start that fails. Real worker in headless Chromium; needs `cargo xtask wasm --dev`.
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createEngine, type EngineClient, type EngineOptions, type RecoveredEvent } from "../src/client.ts";
import { EngineCrashed } from "../src/errors.ts";
import { memoryJournal } from "../src/journal.ts";
import type { StartupPhase } from "../src/startup.ts";

const clients: EngineClient[] = [];

function engine(options: EngineOptions = {}): EngineClient {
  const c = createEngine({ journal: memoryJournal(), ...options });
  clients.push(c);
  return c;
}

afterEach(() => {
  for (const c of clients.splice(0)) c.terminate();
  vi.unstubAllGlobals();
  performance.clearMarks();
  performance.clearMeasures();
});

/** The stand-in worker module (`workers/boot.worker.ts`) in the mode `query` names. */
const BOOT_WORKER = new URL("./workers/boot.worker.ts", import.meta.url);

function bootWorker(query: string): URL {
  const url = new URL(BOOT_WORKER);
  url.search = query;
  return url;
}

// The deadlines below are short; the first load of the stand-in worker (transformed on request by the
// dev server) must not count against them.
beforeAll(async () => {
  const w = new Worker(bootWorker("mode=endless"), { type: "module" });
  await new Promise((resolve, reject) => {
    w.onmessage = resolve;
    w.onerror = (e) => reject(new Error(`the stand-in worker did not load: ${e.message}`));
    w.postMessage({ type: "init" });
  });
  w.terminate();
});

describe("engine startup", () => {
  it("reports every phase in order, with performance marks and a startup measure", async () => {
    const c = engine();
    const phases: StartupPhase[] = [];
    c.onStartup((s) => phases.push(s.phase));
    await c.ready;
    expect(phases).toEqual(["wasm", "engine", "journal", "ready"]);
    expect(c.startup.phase).toBe("ready");
    expect(c.startup.attempt).toBe(1);
    const t = c.startup.timings;
    expect(t.worker).toBe(0);
    for (const [a, b] of [
      ["worker", "wasm"],
      ["wasm", "engine"],
      ["engine", "journal"],
      ["journal", "ready"],
    ] as const) {
      expect(t[b]).toBeGreaterThanOrEqual(t[a] ?? Number.NaN);
    }
    const marks = performance
      .getEntriesByType("mark")
      .map((m) => m.name)
      .filter((n) => n.startsWith("bidcad-engine:"));
    expect(marks).toEqual([
      "bidcad-engine:worker",
      "bidcad-engine:wasm",
      "bidcad-engine:engine",
      "bidcad-engine:journal",
      "bidcad-engine:ready",
    ]);
    expect(performance.getEntriesByName("bidcad-engine:startup")).toHaveLength(1);
  });

  it("waits for a start that keeps progressing longer than the silence deadline (regression)", async () => {
    // The worker reports the wasm phase for 12 s, twice the deadline: a compile on a starved CPU. The deadline is
    // 120 heartbeats long because the gate runs the browser at the lowest priority on a shared machine, where a
    // worker can be starved for seconds.
    // Before, the deadline counted from the spawn and killed (then restarted) a start that was only slow.
    const c = engine({ workerUrl: bootWorker("mode=slow&ms=12000"), timeoutMs: 6_000, respawn: false });
    const crashes: string[] = [];
    c.onCrash((e) => crashes.push(e.reason));
    await c.ready;
    expect(crashes).toEqual([]);
    expect(c.startup.phase).toBe("ready");
    expect(c.startup.timings.journal).toBeGreaterThanOrEqual(11_900);
  });

  it("fails a worker that stops answering during startup, and says so", async () => {
    const c = engine({ workerUrl: bootWorker("mode=silent"), timeoutMs: 500, respawn: false });
    await expect(c.ready).rejects.toBeInstanceOf(EngineCrashed);
    expect(c.startup.phase).toBe("failed");
  });

  it("does not take an engine that is busy and says so for one that stopped (regression)", async () => {
    // An answer waits behind the pictures and textures of a large model on a device without a graphics card. Before,
    // only answers counted as a sign of life, and the engine was restarted in the middle of the work.
    const c = engine({ workerUrl: bootWorker("mode=busy&ms=8000"), timeoutMs: 4_000, respawn: false });
    const crashes: string[] = [];
    c.onCrash((e) => crashes.push(e.reason));
    await c.ready;
    await c.call("cmd.cancel").catch(() => undefined);
    expect(crashes).toEqual([]);
  });

  it("waits for one long picture where the processor draws (regression)", async () => {
    // Opening the timeline made the 3D view of a house smaller; without a graphics card the answer to that took
    // longer than cheap requests had, and the engine was restarted.
    const adapter = encodeURIComponent("ANGLE (Vulkan 1.3.0 (SwiftShader Device))");
    const c = engine({ workerUrl: bootWorker(`mode=still&ms=16500&adapter=${adapter}`), respawn: false });
    const crashes: string[] = [];
    c.onCrash((e) => crashes.push(e.reason));
    await c.ready;
    await c.call("cmd.cancel").catch(() => undefined);
    expect(crashes).toEqual([]);
  });

  it("bounds the whole startup even while it reports progress", async () => {
    const c = engine({
      workerUrl: bootWorker("mode=endless"),
      timeoutMs: 6_000,
      startupLimitMs: 9_000,
      respawn: false,
    });
    const t0 = performance.now();
    await expect(c.ready).rejects.toBeInstanceOf(EngineCrashed);
    expect(performance.now() - t0).toBeGreaterThanOrEqual(8_900);
    expect(c.startup.phase).toBe("failed");
  });

  it("after a first start that failed, the restarted engine journals and gets a new canvas (regression)", async () => {
    // The first worker never answers; the restart is the real engine. Before, the restarted engine never
    // opened its journal (no recovery from a later crash).
    const silent = bootWorker("mode=silent");
    const RealWorker = globalThis.Worker;
    let spawned = 0;
    vi.stubGlobal(
      "Worker",
      class extends RealWorker {
        constructor(url: string | URL, options?: WorkerOptions) {
          spawned += 1;
          super(spawned === 1 ? silent : url, options);
        }
      },
    );
    const journal = memoryJournal();
    // The deadline leaves the real engine (the restart) ample time between the phases it reports.
    const c = engine({ journal, timeoutMs: 5_000 });
    const recovered: RecoveredEvent[] = [];
    c.onRecovered((e) => recovered.push(e));
    // The first `ready` rejects; the engine's `ready` is then the restart's.
    await expect(c.ready).rejects.toBeInstanceOf(EngineCrashed);
    await c.ready;
    expect(spawned).toBe(2);
    expect(c.startup).toMatchObject({ phase: "ready", attempt: 2 });
    expect(recovered).toEqual([{ replayed: 0, skipped: [], needsCanvas: true }]);
    await c.execute("line", {
      points: [
        [0, 0],
        [10, 0],
      ],
    });
    const contents = await journal.load();
    expect(contents.entries.some((e) => e.entry.kind === "committed")).toBe(true);
  });
});
