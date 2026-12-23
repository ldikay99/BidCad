// The 3D view as a realistic picture: when it is made, when it is thrown away and who makes it, with a card's
// worker that only pretends.
import type { Camera3dInfo } from "@bidcad/protocol";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CardReply, CardRequest } from "../src/card/messages.ts";
import { CardShelf } from "../src/card/render.ts";
import { type LiveEngine, LiveRender, type LiveRenderState, poseOf } from "../src/live/render.ts";
import type { RenderJob, render3d } from "../src/render3d.ts";
import { fakeCamera3d } from "../src/testing.ts";

const bitmap = () => ({ width: 30, height: 10, close: vi.fn() }) as unknown as ImageBitmap;

class PretendCard {
  onmessage: ((e: { data: CardReply }) => void) | null = null;
  onerror: ((e: { message: string; preventDefault(): void }) => void) | null = null;
  terminated = false;
  readonly seen: CardRequest[] = [];
  readonly #script: (w: PretendCard, m: CardRequest) => void;
  constructor(script: (w: PretendCard, m: CardRequest) => void) {
    this.#script = script;
  }
  terminate() {
    this.terminated = true;
  }
  say(data: CardReply) {
    queueMicrotask(() => {
      if (!this.terminated) this.onmessage?.({ data });
    });
  }
  postMessage(m: CardRequest) {
    this.seen.push(m);
    this.#script(this, m);
  }
}

/** Opens scenes; pictures are made by hand. */
const opens = (w: PretendCard, m: CardRequest) => {
  if (m.type === "open") w.say({ type: "open", card: "maker model" });
  if (m.type === "control" && m.what === "cancel")
    w.say({ type: "failed", id: m.id, reason: "cancelled", message: "cancelled" });
};

function setup(script: (w: PretendCard, m: CardRequest) => void = opens, processor?: typeof render3d) {
  const cards: PretendCard[] = [];
  const cameras = new Set<(c: Camera3dInfo) => void>();
  const shown: { image: ImageBitmap; turn: number }[] = [];
  const ext = vi.fn(async () => ({ value: {}, bytes: new ArrayBuffer(8), delta: {} }));
  const engine = {
    ext: ext as unknown as LiveEngine["ext"],
    onCamera3d(l: (c: Camera3dInfo) => void) {
      cameras.add(l);
      return () => cameras.delete(l);
    },
    showPicture: (image: ImageBitmap, turn: number) => shown.push({ image, turn }),
  } as LiveEngine;
  const shelf = new CardShelf(60_000);
  const live = new LiveRender(engine, {
    shelf,
    card: {
      createWorker: () => {
        const w = new PretendCard(script);
        cards.push(w);
        return w as unknown as Worker;
      },
    },
    limits: { card: 64, processor: 8 },
    ...(processor ? { render: processor } : {}),
  });
  const states: LiveRenderState[] = [];
  live.onState((s) => states.push(s));
  const look = (over: Partial<Camera3dInfo> = {}) => {
    for (const l of cameras) l(fakeCamera3d(over));
  };
  const asked = (kind: CardRequest["type"]) => cards.flatMap((w) => w.seen.filter((m) => m.type === kind));
  const pictures = () => cards.flatMap((w) => w.seen.flatMap((m) => (m.type === "picture" ? [m] : [])));
  const cancels = () =>
    cards.flatMap((w) => w.seen.filter((m) => m.type === "control" && m.what === "cancel")).length;
  /** The last picture asked for gets this far. */
  const refine = async (samples: number, done = false) => {
    const card = cards.at(-1);
    const id = pictures().at(-1)?.id ?? 0;
    const image = bitmap();
    if (done) card?.say({ type: "picture", id, samples, blob: new Blob([]), image, light: null });
    else card?.say({ type: "preview", id, samples, image });
    await vi.advanceTimersByTimeAsync(0);
    return image;
  };
  return { live, look, shown, states, cards, shelf, ext, asked, pictures, cancels, refine, cameras };
}
const rest = () => vi.advanceTimersByTimeAsync(200);

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("LiveRender", () => {
  it("traces when the camera rests, gets better, and stops", async () => {
    const s = setup();
    s.look();
    await rest();
    expect(s.cards).toHaveLength(0);
    s.live.want(true, 0.001);
    expect(s.live.state.phase).toBe("waiting");
    await rest();
    expect(s.ext).toHaveBeenCalledWith("view3d.scene", { hidden: true });
    expect(s.pictures()[0]).toMatchObject({
      spec: { width: 1200, height: 800, samples: 64, camera: { eye: [0, -0.01, 0] } },
    });
    await s.refine(4);
    expect(s.live.state).toMatchObject({ phase: "refining", samples: 4, limit: 64, on: "card" });
    await s.refine(64, true);
    expect(s.live.state).toMatchObject({ phase: "done", samples: 64 });
    expect(s.shown.map((p) => p.turn)).toEqual([1, 1]);
    // Nothing works any more, however long it stays.
    const before = s.cards[0]?.seen.length;
    await vi.advanceTimersByTimeAsync(600_000);
    expect(s.cards[0]?.seen.length).toBe(before);
    expect(s.states.map((x) => x.phase)).toEqual([
      "waiting",
      "preparing",
      "refining",
      "refining",
      "refining",
      "done",
    ]);
  });

  it("ends a picture as soon as the camera moves, and shows nothing old", async () => {
    const s = setup();
    s.look();
    s.live.want(true);
    await rest();
    const task = s.pictures()[0]?.id ?? 0;
    s.look({ turn: 2, moving: true });
    expect(s.cancels()).toBe(1);
    expect(s.live.state).toMatchObject({ phase: "waiting", samples: 0 });
    // It was on its way.
    const late = bitmap();
    s.cards[0]?.say({ type: "preview", id: task, samples: 8, image: late });
    await rest();
    expect(late.close).toHaveBeenCalled();
    expect(s.shown).toHaveLength(0);
    // Still moving: nobody traces. Then it rests: the scene is on the card already.
    await vi.advanceTimersByTimeAsync(2000);
    expect(s.pictures()).toHaveLength(1);
    s.look({ turn: 3 });
    s.look({ turn: 4 });
    await rest();
    expect(s.pictures()).toHaveLength(2);
    expect(s.asked("open")).toHaveLength(1);
    await s.refine(4);
    expect(s.shown.map((p) => p.turn)).toEqual([4]);
  });

  it("changes colours without tracing again, also while they are only tried", async () => {
    const s = setup();
    s.look({ grade: '{"contrast":5}' });
    s.live.want(true);
    await rest();
    expect(s.pictures()[0]).toMatchObject({ spec: { grade: '{"contrast":5}' }, keep: true });
    await s.refine(64, true);
    const card = s.cards[0];
    const grades = () => card?.seen.flatMap((m) => (m.type === "grade" ? [m.grade] : []));
    // The drawing got another grade: the engine tells, and what is seen stays the same.
    s.look({ grade: '{"contrast":9}' });
    expect(grades()).toEqual(['{"contrast":9}']);
    const image = bitmap();
    card?.say({ type: "graded", id: s.pictures()[0]?.id ?? 0, image });
    await vi.advanceTimersByTimeAsync(0);
    expect(s.shown.at(-1)).toEqual({ image, turn: 1 });
    // A slider moves; what the drawing says meanwhile waits.
    s.live.tryGrade('{"contrast":12}');
    s.live.tryGrade('{"contrast":12}');
    s.look({ grade: "" });
    s.live.tryGrade(null);
    expect(grades()).toEqual(['{"contrast":9}', '{"contrast":12}', ""]);
    await rest();
    expect(s.pictures()).toHaveLength(1);
    // Its light, for the previews of the looks.
    const light = s.live.light();
    const asked = card?.seen.find((m) => m.type === "light");
    card?.say({
      type: "light",
      id: asked?.type === "light" ? asked.id : 0,
      width: 3,
      height: 2,
      light: new ArrayBuffer(48),
    });
    expect(await light).toMatchObject({ width: 3, height: 2 });
    // The next picture begins with the newest.
    s.live.tryGrade('{"glow":5}');
    s.look({ turn: 2 });
    await rest();
    expect(s.pictures()[1]).toMatchObject({ spec: { grade: '{"glow":5}' } });
  });

  it("takes the new scene when the model changed, on the same card", async () => {
    const s = setup();
    s.look();
    s.live.want(true);
    await rest();
    s.look({ turn: 2, scene: 2 });
    await rest();
    expect(s.cards).toHaveLength(1);
    expect(s.asked("open")).toHaveLength(2);
    // While it is still being made there is nothing to trace.
    s.live.want(true, 1, false);
    s.look({ turn: 3, scene: 3 });
    await vi.advanceTimersByTimeAsync(5000);
    expect(s.pictures()).toHaveLength(2);
    s.live.want(true, 1, true);
    await rest();
    expect(s.pictures()).toHaveLength(3);
  });

  it("gives the card back a while after the mode is left", async () => {
    const s = setup();
    s.look();
    s.live.want(true);
    await rest();
    await s.refine(4);
    s.live.want(false);
    expect(s.live.state.phase).toBe("off");
    expect(s.cancels()).toBe(1);
    await vi.advanceTimersByTimeAsync(50_000);
    expect(s.cards[0]?.terminated).toBe(false);
    // Back in time: the scene is still there.
    s.live.want(true);
    await rest();
    expect(s.cards).toHaveLength(1);
    s.live.close();
    expect(s.cameras.size).toBe(0);
    await vi.advanceTimersByTimeAsync(61_000);
    expect(s.cards[0]?.terminated).toBe(true);
  });

  it("lends the card to another picture and goes on after it", async () => {
    const s = setup();
    s.look();
    s.live.want(true);
    await rest();
    const other = s.shelf.take(new ArrayBuffer(8));
    await vi.advanceTimersByTimeAsync(0);
    const stage = await other;
    expect(s.cards).toHaveLength(1);
    expect(s.cancels()).toBe(1);
    await vi.advanceTimersByTimeAsync(5000);
    expect(s.pictures()).toHaveLength(1);
    s.shelf.give(stage);
    await rest();
    expect(s.pictures()).toHaveLength(2);
    expect(s.cards).toHaveLength(1);
  });

  it("starts the card again when it was lost, and goes to the processor when that does not help", async () => {
    const jobs: {
      cancel: ReturnType<typeof vi.fn>;
      preview: (p: { image: ImageBitmap; samples: number }) => void;
    }[] = [];
    const processor = vi.fn(() => {
      const job = { cancel: vi.fn(), preview: (_: { image: ImageBitmap; samples: number }) => {} };
      jobs.push(job);
      return {
        ...job,
        result: new Promise(() => {}),
        onPreview: (l: typeof job.preview) => {
          job.preview = l;
          return () => {};
        },
      } as unknown as RenderJob;
    });
    const s = setup(
      (w, m) => {
        opens(w, m);
        if (m.type === "picture") w.say({ type: "failed", id: m.id, reason: "card", message: "device lost" });
      },
      processor as unknown as typeof render3d,
    );
    s.look();
    s.live.want(true);
    await rest();
    expect(s.live.state).toMatchObject({ phase: "waiting", on: "card" });
    await vi.advanceTimersByTimeAsync(2000);
    expect(s.cards).toHaveLength(2);
    expect(s.cards.every((c) => c.terminated)).toBe(true);
    await vi.advanceTimersByTimeAsync(2000);
    expect(processor).toHaveBeenCalledWith(
      expect.anything(),
      expect.objectContaining({ width: 720, height: 480, samples: 8 }),
    );
    expect(s.live.state).toMatchObject({ on: "processor", why: "device lost" });
    const [sketch, first] = [bitmap(), bitmap()];
    jobs[0]?.preview({ image: sketch, samples: 0 });
    expect(sketch.close).toHaveBeenCalled();
    jobs[0]?.preview({ image: first, samples: 1 });
    expect(s.shown).toHaveLength(1);
    // It stays with the processor from then on.
    s.look({ turn: 2 });
    expect(jobs[0]?.cancel).toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(2000);
    expect(jobs).toHaveLength(2);
    expect(s.cards).toHaveLength(2);
  });

  it("says so when nobody can", async () => {
    const refuse = vi.fn(() => ({
      result: Promise.reject(new Error("no workers")),
      onPreview: () => () => {},
      cancel() {},
    }));
    const s = setup(
      (w) => w.say({ type: "refused", card: false, message: "the scene is wrong" }),
      refuse as unknown as typeof render3d,
    );
    s.look();
    s.live.want(true);
    await vi.advanceTimersByTimeAsync(3000);
    expect(s.live.state).toMatchObject({ phase: "failed", why: "no workers" });
  });
});

describe("poseOf", () => {
  it("measures the angle of view across the picture, in metres", () => {
    const wide = poseOf(fakeCamera3d({ fov: 1, width: 200, height: 100 }), 0.01);
    expect(wide).toMatchObject({ eye: [0, -0.1, 0], up: [0, 0, 1], ortho: 0 });
    expect(wide.fov).toBeCloseTo(1, 12);
    const tall = poseOf(fakeCamera3d({ fov: 1, width: 100, height: 200 }), 1);
    expect(Math.tan(tall.fov / 2)).toBeCloseTo(Math.tan(0.5) / 2, 12);
    const flat = poseOf(fakeCamera3d({ fov: 1, parallel: true, distance: 8 }), 0.5);
    expect(flat.ortho).toBeCloseTo(2 * Math.tan(0.5) * 4, 12);
  });
});
