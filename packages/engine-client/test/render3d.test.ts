// The render pool with workers that only pretend: what it does when they are slow, crash or are refused.
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  defaultRenderWorkers,
  Render3dError,
  type Render3dOptions,
  type RenderSource,
  type RenderWorkerMessage,
  type RenderWorkerRequest,
  render3d,
  renderSize,
} from "../src/render3d.ts";

const GB = 2 ** 30;

/** 2 passes over 3 tiles of 10 x 10. */
const JOBS = [0, 10, 20]
  .flatMap((x) => [[x, 0, 10, 10, 0, 1]])
  .concat([0, 10, 20].map((x) => [x, 0, 10, 10, 1, 4]));

class FakeWorker {
  static all: FakeWorker[] = [];
  /** What a worker does with a request; `undefined`: the usual. */
  static script: (w: FakeWorker, m: RenderWorkerRequest) => boolean = () => false;
  onmessage: ((e: { data: RenderWorkerMessage }) => void) | null = null;
  onerror: ((e: { message: string; preventDefault(): void }) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  terminated = false;
  merged = 0;
  readonly seen: RenderWorkerRequest[] = [];
  constructor() {
    FakeWorker.all.push(this);
  }
  terminate() {
    this.terminated = true;
  }
  say(data: RenderWorkerMessage): boolean {
    queueMicrotask(() => {
      if (!this.terminated) this.onmessage?.({ data });
    });
    return true;
  }
  crash(): boolean {
    queueMicrotask(() => {
      if (!this.terminated) this.onerror?.({ message: "boom", preventDefault() {} });
    });
    return true;
  }
  postMessage(m: RenderWorkerRequest) {
    this.seen.push(m);
    if (FakeWorker.script(this, m)) return;
    if (m.type === "open") {
      this.say({ type: "loaded" });
      this.say({
        type: "open",
        width: 30,
        height: 10,
        jobs: m.jobs ? Uint32Array.from(JOBS.flat()) : new Uint32Array(0),
      });
    } else if (m.type === "tile") this.say({ type: "tile", id: m.id, part: new ArrayBuffer(4) });
    else if (m.type === "merge") this.merged += 1;
    else if (m.type === "finish") {
      this.say({
        type: "finish",
        samples: this.merged === JOBS.length ? 4 : 1,
        blob: new Blob(["x"]),
        image: null,
      });
    }
  }
}

afterEach(() => {
  FakeWorker.all = [];
  FakeWorker.script = () => false;
});

const source = (file = {}): RenderSource => ({
  ext: vi.fn(async () => ({
    value: { byteLength: 8, camera: "Front", width: 30, height: 10, samples: 4, triangles: 1, ...file },
    bytes: new ArrayBuffer(8),
    delta: {},
  })) as unknown as RenderSource["ext"],
});

const start = (options: Render3dOptions = {}, engine = source()) =>
  render3d(engine, { workers: 2, createWorker: () => new FakeWorker() as unknown as Worker, ...options });

describe("render3d", () => {
  it("traces every tile once, reports progress and frees its workers", async () => {
    const engine = source();
    const job = start({ camera: "front" }, engine);
    const states = new Set<string>();
    const fractions: number[] = [];
    job.onProgress((p) => {
      states.add(p.state);
      fractions.push(p.fraction);
    });
    const r = await job.result;
    expect(engine.ext).toHaveBeenCalledWith("view3d.scene", { hidden: true, camera: "front" });
    expect(r).toMatchObject({ width: 30, height: 10, samples: 4, camera: "Front" });
    expect([...states]).toEqual(["preparing", "rendering", "finishing", "done"]);
    expect(fractions).toEqual([...fractions].sort((a, b) => a - b));
    expect(job.progress).toMatchObject({ state: "done", fraction: 1, samplesDone: 4 });
    expect(FakeWorker.all).toHaveLength(3);
    expect(FakeWorker.all.every((w) => w.terminated)).toBe(true);
    const tiles = FakeWorker.all.flatMap((w) => w.seen.flatMap((m) => (m.type === "tile" ? [m.id] : [])));
    expect(tiles.sort()).toEqual([0, 1, 2, 3, 4, 5]);
  });

  it("says how far preparing is, never backwards", async () => {
    // The worker with the picture is the last to have read the scene.
    FakeWorker.script = (w, m) => {
      if (m.type !== "open" || !m.jobs) return false;
      w.say({ type: "loaded" });
      setTimeout(
        () => w.say({ type: "open", width: 30, height: 10, jobs: Uint32Array.from(JOBS.flat()) }),
        5,
      );
      return true;
    };
    const job = start();
    const seen: string[] = [`${job.progress.prepared.done}/${job.progress.prepared.total}`];
    job.onProgress((p) => {
      if (p.state === "preparing" || p.state === "rendering")
        seen.push(`${p.prepared.done}/${p.prepared.total}`);
    });
    await job.result;
    // The scene, then two steps for the worker with the picture and for each of the two others.
    expect([...new Set(seen)]).toEqual(["0/0", "1/7", "2/7", "3/7", "4/7", "5/7", "6/7", "7/7"]);
  });

  it("gives the tile of a crashed worker to another", async () => {
    let crashes = 0;
    FakeWorker.script = (w, m) => {
      if (m.type !== "tile" || crashes >= 2) return false;
      crashes += 1;
      w.crash();
      return true;
    };
    const r = await start().result;
    expect(r.samples).toBe(4);
    expect(FakeWorker.all).toHaveLength(5);
  });

  it("starts over when the worker with the picture crashes, once", async () => {
    let film = 0;
    FakeWorker.script = (w, m) => {
      if (m.type !== "merge" || film > 0) return false;
      film += 1;
      w.crash();
      return true;
    };
    expect((await start().result).samples).toBe(4);
    FakeWorker.all = [];
    FakeWorker.script = (w, m) => m.type === "merge" && w.crash();
    await expect(start().result).rejects.toMatchObject({ code: "crashed" });
    expect(FakeWorker.all.every((w) => w.terminated)).toBe(true);
  });

  it("gives up on workers that never start", async () => {
    FakeWorker.script = (w, m) => m.type === "open" && !m.jobs && w.crash();
    await expect(start().result).rejects.toMatchObject({ code: "crashed" });
    expect(FakeWorker.all.length).toBeLessThan(10);
  });

  it("pauses, goes on, and stops with what there is", async () => {
    const waiting: (() => void)[] = [];
    FakeWorker.script = (w, m) => {
      if (m.type !== "tile") return false;
      waiting.push(() => w.say({ type: "tile", id: m.id, part: new ArrayBuffer(4) }));
      return true;
    };
    const job = start({ workers: 1 });
    await vi.waitFor(() => expect(waiting).toHaveLength(1));
    job.pause();
    expect(job.progress.state).toBe("paused");
    waiting.shift()?.();
    await vi.waitFor(() => expect(job.progress.fraction).toBeGreaterThan(0));
    expect(waiting).toHaveLength(0);
    job.resume();
    await vi.waitFor(() => expect(waiting).toHaveLength(1));
    job.stop();
    expect((await job.result).samples).toBe(1);
    expect(FakeWorker.all.every((w) => w.terminated)).toBe(true);
  });

  it("cancels at any time", async () => {
    const abort = new AbortController();
    const job = start({ signal: abort.signal });
    const late = start();
    late.cancel();
    abort.abort();
    for (const j of [job, late]) {
      await expect(j.result).rejects.toMatchObject({ code: "cancelled" });
      expect(j.progress.state).toBe("cancelled");
    }
    await expect(start({ signal: abort.signal }).result).rejects.toBeInstanceOf(Render3dError);
    expect(FakeWorker.all.every((w) => w.terminated)).toBe(true);
  });

  it("refuses sizes and samples that make no sense before starting a worker", async () => {
    for (const [o, code] of [
      [{ width: 100_000, height: 100_000 }, "too-large"],
      [{ width: 0 }, "bad-params"],
      [{ width: Number.NaN }, "bad-params"],
      [{ samples: 0 }, "bad-params"],
      [{ samples: 1e9 }, "bad-params"],
    ] as const) {
      await expect(start(o).result).rejects.toMatchObject({ code });
    }
    expect(FakeWorker.all).toHaveLength(0);
    FakeWorker.script = (w, m) =>
      m.type === "open" && w.say({ type: "refused", message: "the scene has too many triangles to render" });
    await expect(start().result).rejects.toMatchObject({ code: "too-large" });
  });
});

describe("limits", () => {
  it("keeps cores and memory free", () => {
    expect(defaultRenderWorkers(1e6, 8, 8 * GB)).toBe(6);
    expect(defaultRenderWorkers(1e6, 64, 8 * GB)).toBe(8);
    expect(defaultRenderWorkers(1e6, 2, 8 * GB)).toBe(1);
    expect(defaultRenderWorkers(1e6, 8, 4 * GB)).toBe(2);
    expect(defaultRenderWorkers(1e6, 8, 1 * GB)).toBe(1);
    expect(defaultRenderWorkers(200e6, 16, 8 * GB)).toBe(2);
  });

  it("follows the drawing's shape and says what fits", () => {
    const own = { width: 1600, height: 900 };
    expect(renderSize({}, own)).toEqual(own);
    expect(renderSize({ width: 800 }, own)).toEqual({ width: 800, height: 450 });
    expect(renderSize({ height: 1800 }, own)).toEqual({ width: 3200, height: 1800 });
    expect(renderSize({ width: 3840, height: 2160 }, own, 8 * GB)).toEqual({ width: 3840, height: 2160 });
    expect(() => renderSize({ width: 16000, height: 9000 }, own, 8 * GB)).toThrow(/up to \d+ x \d+ fits/);
    expect(() => renderSize({ width: 3840, height: 2160 }, own, 1 * GB)).toThrow(Render3dError);
  });
});
