// Pictures on the graphics card, with a card's worker that only pretends: which device makes them, and what
// happens when the card is missing, stops half way or is told to stop.
import { afterEach, describe, expect, it, vi } from "vitest";
import { Developer } from "../src/card/developer.ts";
import { type Card, NoCard, openCard } from "../src/card/device.ts";
import { BufferUse } from "../src/card/flags.ts";
import type { CardReply, CardRequest } from "../src/card/messages.ts";
import { CardShelf, type PictureOptions, type RenderDevice, renderPicture } from "../src/card/render.ts";
import { CardCancelled, CardRefused, CardStage, CardUnavailable } from "../src/card/stage.ts";
import { type PictureSpec, Studio, type TraceModule } from "../src/card/studio.ts";
import { CardTracer, type PackedScene } from "../src/card/tracer.ts";
import { PLAIN, Work } from "../src/card/work.ts";
import type { RenderSource, RenderWorkerMessage, RenderWorkerRequest } from "../src/render3d.ts";

class Pretend<Q, A> {
  onmessage: ((e: { data: A }) => void) | null = null;
  onerror: ((e: { message: string; preventDefault(): void }) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  terminated = false;
  readonly seen: Q[] = [];
  readonly #script: (w: Pretend<Q, A>, m: Q) => void;
  constructor(script: (w: Pretend<Q, A>, m: Q) => void) {
    this.#script = script;
  }
  terminate() {
    this.terminated = true;
  }
  say(data: A) {
    queueMicrotask(() => {
      if (!this.terminated) this.onmessage?.({ data });
    });
  }
  crash() {
    queueMicrotask(() => {
      if (!this.terminated) this.onerror?.({ message: "boom", preventDefault() {} });
    });
  }
  postMessage(m: Q) {
    this.seen.push(m);
    this.#script(this, m);
  }
}
type CardWorker = Pretend<CardRequest, CardReply>;
const bitmap = () => ({ width: 30, height: 10, close: vi.fn() }) as unknown as ImageBitmap;

/** A card that makes every picture in two steps. */
const good = (w: CardWorker, m: CardRequest) => {
  if (m.type === "open") w.say({ type: "open", card: "maker model" });
  if (m.type === "picture") {
    w.say({ type: "progress", id: m.id, fraction: 0.5, samples: 2 });
    w.say({ type: "preview", id: m.id, samples: 2, image: bitmap() });
    w.say({ type: "progress", id: m.id, fraction: 1, samples: m.spec.samples });
    w.say({
      type: "picture",
      id: m.id,
      samples: m.spec.samples,
      blob: new Blob(["x"]),
      image: bitmap(),
      light: null,
    });
  }
  if (m.type === "frame") {
    const frame = { timestamp: m.timestamp, close: vi.fn() } as unknown as VideoFrame;
    w.say({ type: "frame", id: m.id, frame });
  }
};

let card: CardWorker | null = null;
const onCard = (script: (w: CardWorker, m: CardRequest) => void) => ({
  createWorker: () => {
    card = new Pretend(script);
    return card as unknown as Worker;
  },
});
/** The processor's workers: one round without tasks, done at once. */
const processor = () =>
  new Pretend<RenderWorkerRequest, RenderWorkerMessage>((w, m) => {
    if (m.type === "load") w.say({ type: "loaded" });
    if (m.type === "prepare") w.say({ type: "prepared", scene: new ArrayBuffer(8) });
    if (m.type === "open") w.say({ type: "open" });
    if (m.type === "next")
      w.say({
        type: "round",
        tasks: [],
        light: null,
        progress: 1,
        last: true,
        cleaning: false,
        begun: 0,
      });
    if (m.type === "finish") w.say({ type: "finish", blob: new Blob(["cpu"]), image: null, light: null });
  }) as unknown as Worker;

const engine = (): RenderSource => ({
  ext: vi.fn(async () => ({
    value: { byteLength: 8, camera: "Front", width: 30, height: 10, samples: 4, triangles: 1 },
    bytes: new ArrayBuffer(8),
    delta: {},
  })) as unknown as RenderSource["ext"],
});
const start = (script: (w: CardWorker, m: CardRequest) => void, options: PictureOptions = {}) =>
  renderPicture(engine(), { workers: 1, createWorker: processor, card: onCard(script), ...options });

afterEach(() => {
  card = null;
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe("renderPicture", () => {
  it("uses the card and says so", async () => {
    const job = start(good);
    const states = new Set<string>();
    const devices: RenderDevice[] = [];
    const previews: number[] = [];
    job.onProgress((p) => states.add(p.state));
    job.onDevice((d) => devices.push(d));
    job.onPreview((p) => previews.push(p.samples));
    const r = await job.result;
    expect(r).toMatchObject({ width: 30, height: 10, samples: 4, camera: "Front" });
    expect([...states]).toEqual(["preparing", "rendering", "finishing", "done"]);
    expect(devices).toEqual([{ on: "card", card: "maker model" }]);
    expect(previews).toEqual([2]);
    expect(job.progress).toMatchObject({ state: "done", fraction: 1, samplesDone: 4, workers: 0 });
    expect(card?.terminated).toBe(true);
    expect(card?.seen.find((m) => m.type === "picture")).toMatchObject({
      spec: { camera: "active", width: 30, height: 10, samples: 4, seed: 1, denoise: true },
    });
  });

  it("falls back to the processor and tells why", async () => {
    const no = "This browser cannot compute on the graphics card.";
    const cases: [(w: CardWorker, m: CardRequest) => void, string][] = [
      [(w, m) => m.type === "open" && w.say({ type: "refused", card: true, message: no }), no],
      [(w) => w.crash(), "boom"],
      [
        // Half way through the picture.
        (w, m) => {
          if (m.type !== "picture") good(w, m);
          else w.say({ type: "failed", id: m.id, reason: "card", message: "device lost" });
        },
        "device lost",
      ],
    ];
    for (const [script, why] of cases) {
      const job = start(script);
      const states: string[] = [];
      job.onProgress((p) => states.push(p.state));
      const r = await job.result;
      expect(await r.blob.text()).toBe("cpu");
      expect(job.device).toEqual({ on: "processor", why });
      expect(job.progress.state).toBe("done");
      expect(states).not.toContain("failed");
      expect(card?.terminated).toBe(true);
    }
  });

  it("takes the samples meant for the processor only when the processor makes the picture", async () => {
    const onIt = start((w) => w.crash(), { samples: 16, processorSamples: 8 });
    expect((await onIt.result).samples).toBe(8);
    const byCard = start(good, { samples: 16, processorSamples: 8 });
    expect((await byCard.result).samples).toBe(16);
  });

  it("does what it was told about the device", async () => {
    const cpu = start(good, { device: "processor" });
    expect(await (await cpu.result).blob.text()).toBe("cpu");
    expect(cpu.device).toEqual({ on: "processor", why: "" });
    expect(card).toBeNull();
    const only = start((w) => w.crash(), { device: "card" });
    await expect(only.result).rejects.toMatchObject({ code: "crashed" });
  });

  it("refuses what no device can do", async () => {
    // (And the scene is asked for in the shape of the picture.)
    const e = engine();
    const job = renderPicture(e, { width: 90, height: 160, card: onCard(good) });
    await job.result;
    expect(e.ext).toHaveBeenCalledWith("view3d.scene", { hidden: true, shape: 90 / 160 });
    expect(job.progress).toMatchObject({ width: 90, height: 160, prepared: { done: 2, total: 2 } });
    card = null;
    await expect(start(good, { samples: 0 }).result).rejects.toMatchObject({ code: "bad-params" });
    await expect(start(good, { width: 1e6 }).result).rejects.toMatchObject({ code: "too-large" });
    expect(card).toBeNull();
  });

  it("cancels at once and frees the card", async () => {
    const job = start((w, m) => m.type === "open" && good(w, m));
    await vi.waitFor(() => expect(job.progress.state).toBe("rendering"));
    job.pause();
    expect(job.progress.state).toBe("paused");
    job.resume();
    job.cancel();
    expect(job.progress.state).toBe("cancelled");
    expect(card?.terminated).toBe(true);
    await expect(job.result).rejects.toMatchObject({ code: "cancelled" });
    const controls = card?.seen.flatMap((m) => (m.type === "control" ? [m.what] : []));
    expect(controls).toEqual(["pause", "resume"]);
    const abort = new AbortController();
    abort.abort();
    await expect(start(good, { signal: abort.signal }).result).rejects.toMatchObject({ code: "cancelled" });
  });
});

describe("CardShelf", () => {
  /** Workers that make pictures, and how many of them there were. */
  const shelved = (script: (w: CardWorker, m: CardRequest) => void = good) => {
    const workers: CardWorker[] = [];
    const card = {
      createWorker: () => {
        const w: CardWorker = new Pretend(script);
        workers.push(w);
        return w as unknown as Worker;
      },
    };
    const shelf = new CardShelf(60_000);
    const make = () => renderPicture(engine(), { keep: shelf, card, workers: 1, createWorker: processor });
    const sent = () => workers.map((w) => w.seen.flatMap((m) => (m.type === "control" ? [] : [m.type])));
    return { shelf, make, workers, sent };
  };

  it("opens the card once for several pictures, and gives it back after a while", async () => {
    vi.useFakeTimers();
    const s = shelved();
    await s.make().result;
    await s.make().result;
    expect(s.sent()).toEqual([["open", "picture", "open", "picture"]]);
    expect(s.workers[0]?.terminated).toBe(false);
    vi.advanceTimersByTime(59_000);
    expect(s.workers[0]?.terminated).toBe(false);
    vi.advanceTimersByTime(2_000);
    expect(s.workers[0]?.terminated).toBe(true);
    await s.make().result;
    expect(s.workers).toHaveLength(2);
    s.shelf.drop();
    expect(s.workers[1]?.terminated).toBe(true);
  });

  it("keeps the scene of a cancelled picture, for the one that waits", async () => {
    let finish = false;
    const s = shelved((w, m) => {
      if (m.type !== "picture" || finish) good(w, m);
    });
    const first = s.make();
    await vi.waitFor(() => expect(first.progress.state).toBe("rendering"));
    first.cancel();
    await expect(first.result).rejects.toMatchObject({ code: "cancelled" });
    finish = true;
    await s.make().result;
    expect(s.workers).toHaveLength(1);
    expect(s.workers[0]?.seen.flatMap((m) => (m.type === "control" ? [m.what] : []))).toEqual(["cancel"]);

    // Cancelled while the scene is still on its way: the next one waits for the card and uses it.
    const early = s.make();
    const next = s.make();
    early.cancel();
    await next.result;
    expect(s.workers).toHaveLength(1);
  });

  it("does not keep what was dropped, nor a card that gave up", async () => {
    let fail = false;
    const s = shelved((w, m) => {
      if (m.type === "picture" && fail) w.say({ type: "failed", id: m.id, reason: "card", message: "lost" });
      else good(w, m);
    });
    // The drawing changes while the picture is made: it is finished, and the card is given back.
    const job = s.make();
    job.onDevice(() => s.shelf.drop());
    await job.result;
    expect(s.workers[0]?.terminated).toBe(true);
    fail = true;
    const lost = s.make();
    expect(await (await lost.result).blob.text()).toBe("cpu");
    expect(lost.device).toEqual({ on: "processor", why: "lost" });
    fail = false;
    await s.make().result;
    expect(s.workers).toHaveLength(3);
  });

  it("falls back when the next scene cannot be taken", async () => {
    let opens = 0;
    const s = shelved((w, m) => {
      if (m.type === "open" && ++opens === 2) w.say({ type: "refused", card: true, message: "full" });
      else good(w, m);
    });
    await s.make().result;
    const second = s.make();
    await second.result;
    expect(second.device).toEqual({ on: "processor", why: "full" });
    expect(s.workers[0]?.terminated).toBe(true);
    await s.make().result;
    expect(s.workers).toHaveLength(2);
    s.shelf.drop();
  });
});

describe("CardStage", () => {
  const spec = { camera: 0, width: 30, height: 10, samples: 4 } as const;
  const open = (script: (w: CardWorker, m: CardRequest) => void) =>
    CardStage.open(new ArrayBuffer(8), onCard(script));

  it("tells a card that cannot from a scene that is wrong", async () => {
    const refuse = (yes: boolean) => (w: CardWorker) => w.say({ type: "refused", card: yes, message: "no" });
    await expect(open(refuse(true))).rejects.toBeInstanceOf(CardUnavailable);
    await expect(open(refuse(false))).rejects.toBeInstanceOf(CardRefused);
  });

  it("makes frames in order and keeps the scene for all of them", async () => {
    const s = await open(good);
    const frames = await Promise.all([0, 1, 2].map((i) => s.frame(spec, i * 1000, 1000).result));
    expect(frames.map((f) => f.timestamp)).toEqual([0, 1000, 2000]);
    expect(card?.seen.filter((m) => m.type === "open")).toHaveLength(1);
    s.close();
    await expect(s.picture(spec).result).rejects.toBeInstanceOf(CardCancelled);
  });

  it("gives up on a worker that says nothing, but not on a paused one", async () => {
    const s = await open((w, m) => m.type === "open" && good(w, m));
    vi.useFakeTimers();
    const t = s.picture(spec);
    t.pause();
    vi.advanceTimersByTime(60_000);
    expect(card?.terminated).toBe(false);
    t.resume();
    vi.advanceTimersByTime(25_000);
    await expect(t.result).rejects.toBeInstanceOf(CardUnavailable);
    expect(card?.terminated).toBe(true);
  });

  it("closes pictures nobody waits for", async () => {
    const image = bitmap();
    await open((w, m) => {
      good(w, m);
      if (m.type === "open") w.say({ type: "preview", id: 77, samples: 1, image });
    });
    await vi.waitFor(() => expect(image.close).toHaveBeenCalled());
  });
});

describe("openCard", () => {
  const gpu = (adapter: unknown) => ({ requestAdapter: async () => adapter }) as unknown as GPU;
  const limits = { maxStorageBufferBindingSize: 2 ** 27, maxBufferSize: 2 ** 28 };

  it("says why there is none", async () => {
    await expect(openCard({ requestAdapter: null } as unknown as GPU)).rejects.toBeInstanceOf(NoCard);
    await expect(openCard(gpu(null))).rejects.toThrow("no access to a graphics card");
    const imitation = { info: { isFallbackAdapter: true }, features: new Set(), limits };
    await expect(openCard(gpu(imitation))).rejects.toThrow("imitation");
    const broken = { info: {}, features: new Set(), limits, requestDevice: () => Promise.reject("busy") };
    await expect(openCard(gpu(broken))).rejects.toThrow("busy");
  });

  it("asks for no more than the card has, and for no feature it lacks", async () => {
    const requestDevice = vi.fn(async () => ({ limits }));
    const plain = { info: { vendor: "maker" }, features: new Set<string>(), limits, requestDevice };
    const c = await openCard(gpu(plain));
    expect(c).toMatchObject({ name: "maker", clock: false, maxBinding: 2 ** 27 });
    expect(requestDevice).toHaveBeenCalledWith({ requiredFeatures: [], requiredLimits: limits });
  });
});

describe("what is read back from the card", () => {
  interface Buffer {
    label?: string;
    size: number;
    usage: number;
  }
  /** A card that only copies buffers, and says no where a real one does. */
  function copyist(): Card {
    const device = {
      lost: new Promise(() => undefined),
      addEventListener: () => undefined,
      createTexture: ({ size: [width, height] }: { size: [number, number] }) => ({
        width,
        height,
        createView: () => ({}),
        destroy: () => undefined,
      }),
      createBuffer: (b: Buffer) => ({
        ...b,
        mapAsync: async () => undefined,
        getMappedRange: () => new ArrayBuffer(b.size),
        destroy: () => undefined,
      }),
      createBindGroupLayout: () => ({}),
      createPipelineLayout: () => ({}),
      createShaderModule: () => ({}),
      createComputePipelineAsync: async () => ({}),
      createBindGroup: () => ({}),
      createCommandEncoder: () => ({
        copyBufferToBuffer(from: Buffer, _: number, to: Buffer) {
          if (!(from.usage & BufferUse.COPY_SRC)) throw new Error(`"${from.label}" cannot be read`);
          if (!(to.usage & BufferUse.COPY_DST)) throw new Error("nothing can be written there");
        },
        finish: () => undefined,
      }),
      queue: { submit: () => undefined, writeBuffer: () => undefined },
    };
    return { device: device as unknown as GPUDevice, name: "copyist", clock: false, maxBinding: 2 ** 27 };
  }
  async function open() {
    const work = new Work(copyist(), () => "");
    await Promise.all([CardTracer.compile(work, PLAIN), Developer.compile(work)]);
    const scene: PackedScene = {
      counts: () => new Uint32Array(3),
      living: () => false,
      takeBuffer: () => new Uint8Array(16),
    };
    const tracer = new CardTracer(work, scene);
    const developer = new Developer(work, scene, {} as ConstructorParameters<typeof Developer>[2]);
    developer.room(8, 4);
    return { work, developer, film: tracer.film(8, 4) };
  }

  it("is the light of a finished picture, for its colours", async () => {
    const { work, developer } = await open();
    const light = await work.read(await developer.keep(), 8 * 4 * 8);
    expect(light.byteLength).toBe(8 * 4 * 8);
    expect(developer.kept()?.buffer).toBe(await developer.keep());
  });

  // Every buffer that `Work.read` and `Work.piece` copy to the page.
  it.each(["counters", "measured", "before", "film"])("may be read: %s", async (name) => {
    const { work, film } = await open();
    const from = name === "film" ? film.light : work.named(name);
    expect(from.usage & BufferUse.COPY_SRC).toBeTruthy();
    await expect(work.read(from)).resolves.toBeInstanceOf(ArrayBuffer);
  });

  it("is exposed before frames mix their edges, and not a second time after", async () => {
    const { work, developer, film } = await open();
    const ran: string[] = [];
    const how: number[][] = [];
    const run = vi.spyOn(work, "run").mockImplementation((_, __, kernel) => void ran.push(kernel));
    const write = work.write.bind(work);
    vi.spyOn(work, "write").mockImplementation((name, data) => {
      if (name === "how") how.push([...(data as Float32Array)]);
      else write(name, data);
    });
    vi.spyOn(work, "fits").mockImplementation(async (make) => {
      make();
      return true;
    });
    vi.spyOn(work, "piece").mockImplementation(async (record) => {
      record({} as GPUComputePassEncoder);
      return { counters: new Uint32Array(8), ms: 1 } as unknown as Awaited<ReturnType<typeof work.piece>>;
    });
    const view = { settings: () => new Uint32Array(92), grade: () => new Float32Array(64).fill(7) };
    type View = Parameters<typeof developer.develop>[0];
    const given = { view: view as unknown as View, last: new Uint32Array(16), moves: true, blurs: true };
    expect(await developer.swiftRoom(8, 4)).toBe(true);
    await developer.develop(view as unknown as View, film, true, undefined, () => "", 0, given);
    expect(run).toHaveBeenCalled();
    const order = ["join", "measure", "expose", "steady", "sweep", "blend", "develop"];
    expect(ran.filter((k) => order.includes(k))).toEqual(order);
    // Measured numbers for the light, then gains of one: the picture is not turned down again.
    expect(how.map((h) => h.slice(0, 8))).toEqual([Array(8).fill(7), Array(8).fill(1)]);
    expect(how[1]?.[10]).toBe(0);
    expect(how[1]?.[11]).toBe(0);
  });

  it("is told to be on its way while a frame of a video takes long", async () => {
    const card = copyist();
    const pose = { eye: [0, 0, 0], target: [0, 1, 0], up: [0, 0, 1], fov: 1 };
    class View {
      static look = () => new View();
      setLevel() {}
      shareLevel() {}
      settings = () => new Uint32Array(92);
      free() {}
    }
    class Scene {
      counts = () => new Uint32Array(3);
      living = () => false;
      takeBuffer = () => new Uint8Array(16);
    }
    vi.spyOn(Work.prototype, "fits").mockImplementation(async (make) => {
      make();
      return true;
    });
    vi.spyOn(Work.prototype, "read").mockResolvedValue(new ArrayBuffer(16));
    vi.spyOn(CardTracer.prototype, "lookAround").mockResolvedValue(undefined);
    vi.spyOn(CardTracer.prototype, "forget").mockReturnValue(undefined);
    vi.spyOn(Developer.prototype, "develop").mockResolvedValue({} as GPUTexture);
    vi.spyOn(CardTracer.prototype, "sample").mockImplementation(async (...given) => {
      for (const share of [0.3, 0.6]) await given[6]?.onPart?.(share, 1);
      return 1;
    });
    const module = { CardScene: Scene, CardView: View, kernelSource: () => "" } as unknown as TraceModule;
    const limits = { maxBufferSize: 2 ** 28, maxTextureDimension2D: 8192 };
    Object.assign(card.device, { limits, destroy: () => undefined });
    const studio = await Studio.open(module, new Uint8Array(8), card);
    const told = vi.fn();
    const spec = { camera: pose, width: 8, height: 4, samples: 128 } as unknown as PictureSpec;
    await studio.frame(spec, undefined, told);
    expect(told).toHaveBeenCalledTimes(2);
  });
});
