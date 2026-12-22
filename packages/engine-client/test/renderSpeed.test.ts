// How long a render will take, with workers that only pretend to be measured.
import { beforeEach, describe, expect, it } from "vitest";
import type { RenderWorkerMessage, RenderWorkerRequest } from "../src/render3d.ts";
import { estimateRender3d, forgetRenderSpeed, learn, work } from "../src/renderSpeed.ts";

const made: FakeWorker[] = [];

/** Traces 100 paths per ms. */
class FakeWorker {
  static broken = false;
  onmessage: ((e: { data: RenderWorkerMessage }) => void) | null = null;
  terminated = false;
  constructor() {
    made.push(this);
  }
  terminate() {
    this.terminated = true;
  }
  postMessage(m: RenderWorkerRequest) {
    const say = (data: RenderWorkerMessage) => queueMicrotask(() => this.onmessage?.({ data }));
    if (FakeWorker.broken) say({ type: "crash", message: "boom" });
    else if (m.type === "load") say({ type: "loaded" });
    else if (m.type === "measure") say({ type: "speed", paths: 100 * m.ms, ms: m.ms });
  }
}

const options = {
  width: 1000,
  height: 500,
  samples: 8,
  workers: 4,
  createWorker: () => new FakeWorker() as unknown as Worker,
};

beforeEach(() => {
  forgetRenderSpeed();
  made.length = 0;
  FakeWorker.broken = false;
});

describe("estimateRender3d", () => {
  it("tests the computer once, on all workers, and frees them", async () => {
    const small = await estimateRender3d(options);
    expect(made).toHaveLength(4);
    expect(made.every((w) => w.terminated)).toBe(true);
    const large = await estimateRender3d({ ...options, width: 2000, height: 1000 });
    expect(made).toHaveLength(4);
    expect(small.fromRenders).toBe(false);
    expect(large.tracingMs / small.tracingMs).toBeCloseTo(work(2e6, 8) / work(5e5, 8));
    expect(large.finishingMs).toBeCloseTo(4 * small.finishingMs);
    expect(large.preparingMs).toBe(small.preparingMs);
    expect(small.totalMs).toBeCloseTo(small.preparingMs + small.tracingMs + small.finishingMs);
  });

  it("knows from the last render without a test", async () => {
    learn({ building: 0.01, tracing: 0.02, finishing: 0.001 });
    const e = await estimateRender3d({ ...options, triangles: 100_000 });
    expect(made).toHaveLength(0);
    expect(e.fromRenders).toBe(true);
    expect(e.tracingMs).toBeCloseTo((work(500_000, 8) * 0.02) / 4);
    expect(e.finishingMs).toBeCloseTo(500);
    expect(e.preparingMs).toBeGreaterThan(1000);
  });

  it("counts what is done once, and that clean parts need fewer samples", () => {
    expect(work(100, 4)).toBe(400);
    expect(work(1e6, 16) - work(1e6, 8)).toBe(8e6);
    expect(work(1e6, 8)).toBeGreaterThan(8e6);
    expect(work(1e6, 64)).toBeLessThan(4 * work(1e6, 16));
  });

  it("refuses sizes that make no sense, and says when there is no renderer", async () => {
    for (const o of [
      { width: 0 },
      { samples: 0 },
      { width: Number.NaN },
      { height: Number.POSITIVE_INFINITY },
    ])
      await expect(estimateRender3d({ ...options, ...o })).rejects.toMatchObject({ code: "bad-params" });
    FakeWorker.broken = true;
    await expect(estimateRender3d(options)).rejects.toMatchObject({ code: "crashed" });
    expect(made.every((w) => w.terminated)).toBe(true);
  });
});
