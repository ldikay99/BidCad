// Pictures of materials, with a worker that only pretends to make them.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { MaterialPictures } from "../src/materialPicture.ts";
import type { RenderWorkerMessage, RenderWorkerRequest } from "../src/render3d.ts";

const made: FakeWorker[] = [];
class FakeWorker {
  static broken = false;
  onmessage: ((e: { data: RenderWorkerMessage }) => void) | null = null;
  terminated = false;
  asked: string[] = [];
  constructor() {
    made.push(this);
  }
  terminate() {
    this.terminated = true;
  }
  postMessage(m: RenderWorkerRequest) {
    const say = (data: RenderWorkerMessage) => queueMicrotask(() => this.onmessage?.({ data }));
    if (m.type === "load") say({ type: "loaded" });
    if (m.type !== "material") return;
    this.asked.push(m.material);
    if (FakeWorker.broken) say({ type: "crash", message: "boom" });
    else
      say({ type: "material", id: m.id, image: { width: m.side, close: vi.fn() } as unknown as ImageBitmap });
  }
}
const pictures = (idleMs?: number) =>
  new MaterialPictures({
    createWorker: () => new FakeWorker() as unknown as Worker,
    ...(idleMs === undefined ? {} : { idleMs }),
  });
const ball = (name: string) => ({ material: { name }, shape: "ball" as const, side: 64 });

beforeEach(() => {
  made.length = 0;
  FakeWorker.broken = false;
});

describe("MaterialPictures", () => {
  it("makes one after the other and only the newest of a key", async () => {
    const p = pictures();
    const [first, old, newest, other] = await Promise.all([
      p.picture("ball", ball("a")),
      p.picture("ball", ball("b")),
      p.picture("ball", ball("c")),
      p.picture("tile", ball("d")),
    ]);
    // (The worker was not there yet: none of the three had begun.)
    expect([first, old]).toEqual([null, null]);
    expect(newest?.width).toBe(64);
    expect(other).not.toBeNull();
    expect(made).toHaveLength(1);
    expect(made[0]?.asked).toEqual(['{"name":"c"}', '{"name":"d"}']);
    p.close();
    expect(made[0]?.terminated).toBe(true);
  });

  it("goes without pictures when the worker keeps crashing", async () => {
    FakeWorker.broken = true;
    const p = pictures();
    expect(await Promise.all([p.picture("a", ball("a")), p.picture("b", ball("b"))])).toEqual([null, null]);
    expect(await p.picture("c", ball("c"))).toBeNull();
    expect(made).toHaveLength(2);
    expect(made.every((w) => w.terminated)).toBe(true);
  });

  it("frees the worker when nothing is asked for", async () => {
    const p = pictures(5);
    await p.picture("a", ball("a"));
    await vi.waitFor(() => expect(made[0]?.terminated).toBe(true));
    expect(await p.picture("a", ball("a"))).not.toBeNull();
    expect(made).toHaveLength(2);
    p.close();
  });
});
