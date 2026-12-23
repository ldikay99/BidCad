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

/** What the worker with the picture wants done, as `[share, brings]`: a sketch, two passes over three tiles,
 * and the noise in two bands. */
const ROUNDS: [number, number][][] = [
  [[0.1, 0]],
  [1, 1, 1, 4, 4, 4].map((brings) => [0.15, brings]),
  [
    [0, 0],
    [0, 0],
  ],
];
const TASKS = 9;

class FakeWorker {
  static all: FakeWorker[] = [];
  /** What a worker does with a request; `undefined`: the usual. */
  static script: (w: FakeWorker, m: RenderWorkerRequest) => boolean = () => false;
  onmessage: ((e: { data: RenderWorkerMessage }) => void) | null = null;
  onerror: ((e: { message: string; preventDefault(): void }) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  terminated = false;
  merged = 0;
  round = 0;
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
    if (m.type === "load") this.say({ type: "loaded" });
    else if (m.type === "prepare") {
      this.say({ type: "preparing", share: 0.5 });
      this.say({ type: "prepared", scene: new ArrayBuffer(8) });
    } else if (m.type === "open") this.say({ type: "open" });
    else if (m.type === "next") {
      const at = m.last ? ROUNDS.length - 1 : this.round++;
      this.say({
        type: "round",
        tasks: (ROUNDS[at] ?? []).map(([share, brings]) => ({
          task: at === ROUNDS.length - 1 ? null : new ArrayBuffer(4),
          share,
          brings,
        })),
        light: at === 1 ? new ArrayBuffer(4) : null,
        progress: at > 1 && !m.last ? 1 : 0,
        last: at === ROUNDS.length - 1,
      });
    } else if (m.type === "bring") this.say({ type: "brought", id: m.id, task: new ArrayBuffer(4) });
    else if (m.type === "task") this.say({ type: "part", id: m.id, part: new ArrayBuffer(4) });
    else if (m.type === "merge") this.merged += 1;
    else if (m.type === "finish")
      this.say({ type: "finish", blob: new Blob(["x"]), image: null, light: null });
  }
}

/** The worker with the picture. */
const film = () => FakeWorker.all.filter((w) => w.seen.some((m) => m.type === "open" && m.picture)).at(-1);
const finishing = () =>
  film()?.round === ROUNDS.length || film()?.seen.some((m) => m.type === "next" && m.last) === true;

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
  it("does every task once, reports progress and frees its workers", async () => {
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
    // One makes the scene ready and leaves, one has the picture, two trace.
    expect(FakeWorker.all).toHaveLength(4);
    expect(FakeWorker.all.every((w) => w.terminated)).toBe(true);
    const kinds = FakeWorker.all.map((w) => w.seen.map((m) => m.type));
    expect(kinds[0]).toEqual(["load", "prepare"]);
    const done = FakeWorker.all.flatMap((w) => w.seen.flatMap((m) => (m.type === "task" ? [m.id] : [])));
    expect(done.sort((a, b) => a - b)).toEqual(Array.from({ length: TASKS }, (_, i) => i + 1));
    expect(film()?.merged).toBe(TASKS);
    // Both remember the light before they trace the picture.
    for (const k of kinds.slice(2)) expect(k).toContain("remember");
  });

  it("says how far preparing is, never backwards", async () => {
    const job = start();
    const seen = [job.progress.prepared];
    job.onProgress((p) => seen.push(p.prepared));
    await job.result;
    expect(seen[0]).toEqual({ done: 0, total: 0 });
    const shares = seen.filter((p) => p.total > 0).map((p) => p.done);
    expect(shares).toEqual([...shares].sort((a, b) => a - b));
    // Half of the scene, all of it, the workers one by one, and the end.
    expect(shares).toEqual(expect.arrayContaining([0, 43, 85, 90, 95, 100]));
  });

  it("gives the task of a crashed worker to another", async () => {
    let crashes = 0;
    FakeWorker.script = (w, m) => {
      if (m.type !== "task" || crashes >= 2) return false;
      crashes += 1;
      w.crash();
      return true;
    };
    const r = await start().result;
    expect(r.samples).toBe(4);
    expect(FakeWorker.all).toHaveLength(6);
    expect(film()?.merged).toBe(TASKS);
  });

  it("finishes the picture though the workers are lost at the end", async () => {
    FakeWorker.script = (w, m) => m.type === "task" && finishing() && w.crash();
    expect((await start({ workers: 1 }).result).samples).toBe(4);
    expect((await start({ workers: 2 }).result).samples).toBe(4);
    expect(FakeWorker.all.at(-1)?.terminated).toBe(true);
  });

  it("starts over when the worker with the picture crashes, once", async () => {
    let lost = 0;
    FakeWorker.script = (w, m) => {
      if (m.type !== "merge" || lost > 0) return false;
      lost += 1;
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
    FakeWorker.script = (w, m) => m.type === "open" && !m.picture && w.crash();
    await expect(start().result).rejects.toMatchObject({ code: "crashed" });
    expect(FakeWorker.all.length).toBeLessThan(10);
  });

  it("pauses, goes on, and stops with what there is", async () => {
    const waiting: (() => void)[] = [];
    FakeWorker.script = (w, m) => {
      if (m.type !== "task" || finishing()) return false;
      waiting.push(() => w.say({ type: "part", id: m.id, part: new ArrayBuffer(4) }));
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
    // The first sample of every pixel is taken yet, and nothing after it.
    job.stop();
    for (let i = 0; i < 3; i++) {
      await vi.waitFor(() => expect(waiting).toHaveLength(1));
      waiting.shift()?.();
    }
    expect((await job.result).samples).toBe(1);
    // The sketch, one pass, and the noise.
    expect(film()?.merged).toBe(1 + 3 + 2);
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
      m.type === "prepare" &&
      w.say({ type: "refused", message: "the scene has too many triangles to render" });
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
    expect(defaultRenderWorkers(200e6, 16, 8 * GB)).toBe(6);
    expect(defaultRenderWorkers(1.5e9, 16, 8 * GB)).toBe(1);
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
