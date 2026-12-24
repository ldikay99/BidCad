// The page and the worker of the card together, with a card that only pretends: a frame of a video may take as long
// as it needs while the card works, and a card that is silent is given up.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Developer } from "../src/card/developer.ts";
import type { Card } from "../src/card/device.ts";
import type { CardRequest } from "../src/card/messages.ts";
import { CardStage, CardUnavailable } from "../src/card/stage.ts";
import { type CameraPose, Studio } from "../src/card/studio.ts";
import { CardTracer } from "../src/card/tracer.ts";
import { Work } from "../src/card/work.ts";

/** The room that the scene was told of, whether it has forms stored once, and the kernels asked for: number and needs. */
const scene = vi.hoisted(() => ({
  room: 0,
  copies: undefined as (() => boolean) | undefined,
  kernels: [] as unknown[][],
}));
/** Bytes on the card: what there is, and the buffers that are there. */
const memory = vi.hoisted(() => ({ all: 2 ** 40, had: new Map<object, number>() }));

vi.mock("#wasm-trace", () => {
  class CardScene {
    counts = () => new Uint32Array(3);
    constructor(_: Uint8Array, room: number) {
      scene.room = room;
    }
    free() {}
    living = () => false;
    copies = scene.copies;
    retake = () => true;
    takeBuffer = () => new Uint8Array(16);
  }
  class CardView {
    static look = () => new CardView();
    setTime() {}
    setLevel() {}
    shareLevel() {}
    setAim() {}
    settings = () => new Uint32Array(92);
    free() {}
  }
  class FinishPlan {}
  const functions = {
    default: async () => undefined,
    kernelSource: (...given: unknown[]) => {
      scene.kernels.push(given);
      return "";
    },
    finishRecipe: () => undefined,
  };
  return { ...functions, CardScene, CardView, FinishPlan };
});
vi.mock("../src/card/device.ts", async (original) => ({
  ...(await original<typeof import("../src/card/device.ts")>()),
  openCard: async (): Promise<Card> => {
    const device = {
      lost: new Promise(() => undefined),
      limits: { maxBufferSize: 2 ** 28, maxTextureDimension2D: 8192 },
      addEventListener: () => undefined,
      createTexture: () => ({ destroy: () => undefined }),
      createBuffer: (b: { size: number }) => {
        const made = { destroy: () => memory.had.delete(made) };
        memory.had.set(made, b.size);
        return made;
      },
      pushErrorScope: () => undefined,
      popErrorScope: async () => {
        const used = [...memory.had.values()].reduce((sum, b) => sum + b, 0);
        return used > memory.all ? { message: "out of memory" } : null;
      },
      createBindGroupLayout: () => ({}),
      createPipelineLayout: () => ({}),
      createShaderModule: () => ({}),
      createComputePipelineAsync: async () => ({}),
      createBindGroup: () => ({}),
      queue: { submit: () => undefined, writeBuffer: () => undefined },
      destroy: () => undefined,
    };
    return { device: device as unknown as GPUDevice, name: "maker model", clock: false, maxBinding: 2 ** 27 };
  },
}));

const spec = { camera: 0, width: 32, height: 16, samples: 256 };
const terminate = vi.fn();
/** How often the card gives something back while it makes a frame, ms, and how often in all. */
let pieces = { every: 500, count: 0 };

beforeEach(async () => {
  terminate.mockClear();
  vi.stubGlobal("OffscreenCanvas", class {});
  vi.stubGlobal(
    "VideoFrame",
    class {
      timestamp: number;
      constructor(_: unknown, o: { timestamp: number }) {
        this.timestamp = o.timestamp;
      }
      close() {}
    },
  );
  vi.spyOn(Studio.prototype, "canvas").mockReturnValue({} as GPUCanvasContext);
  vi.spyOn(Studio.prototype, "show").mockReturnValue(undefined);
  vi.spyOn(Work.prototype, "read").mockResolvedValue(new ArrayBuffer(16));
  vi.spyOn(Work.prototype, "fits").mockImplementation(async (make) => {
    make();
    return true;
  });
  vi.spyOn(CardTracer.prototype, "lookAround").mockResolvedValue(undefined);
  vi.spyOn(CardTracer.prototype, "forget").mockReturnValue(undefined);
  vi.spyOn(Developer.prototype, "reuse").mockResolvedValue(undefined);
  vi.spyOn(Developer.prototype, "develop").mockResolvedValue({} as GPUTexture);
  vi.spyOn(CardTracer.prototype, "sample").mockImplementation(async (...given) => {
    // (The small trial picture before the first one asks for few.)
    if (given[5] < spec.samples) return given[5];
    for (let i = 0; i < pieces.count; i++) {
      await new Promise((resolve) => setTimeout(resolve, pieces.every));
      await given[6]?.onPart?.(i / pieces.count, 1);
    }
    return given[5];
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** The page's side, joined to the real worker's program. */
async function open(): Promise<CardStage> {
  const page = { onmessage: null as ((e: { data: unknown }) => void) | null };
  vi.stubGlobal("postMessage", (data: unknown) => queueMicrotask(() => page.onmessage?.({ data })));
  await import("../src/card/cardWorker.ts");
  const scope = globalThis as unknown as { onmessage: (e: { data: CardRequest }) => void };
  const worker = Object.assign(page, {
    postMessage: (data: CardRequest) => scope.onmessage({ data }),
    terminate,
  });
  return CardStage.open(new ArrayBuffer(8), { createWorker: () => worker as unknown as Worker });
}

it("opens a scene for what this card lets a kernel see, and says so when it has no room", async () => {
  vi.mocked(Work.prototype.fits).mockRestore();
  try {
    (await open()).close();
    expect(scene.room).toBe(2 ** 27);
    memory.all = 2 ** 20;
    memory.had.clear();
    await expect(open()).rejects.toThrow("the scene does not fit on the graphics card");
    await expect(open()).rejects.toBeInstanceOf(CardUnavailable);
  } finally {
    memory.all = 2 ** 40;
  }
});

it("compiles the kernels that know triangles again for a scene with forms stored once, and no others", async () => {
  const opened = async (copies?: () => boolean) => {
    [scene.copies, scene.kernels] = [copies, []];
    (await open()).close();
    return scene.kernels;
  };
  // A module from before has no such scenes.
  expect((await opened()).every(([, living, copies]) => !living && !copies)).toBe(true);
  const [first, again] = [await opened(() => true), await opened(() => true)];
  const all = first.length - 3;
  expect(first.slice(0, all).every(([, , copies]) => copies === false)).toBe(true);
  // Cells, trace and shade.
  expect(first.slice(all)).toEqual([0, 2, 3].map((which) => [which, false, true]));
  // The next scene is most likely the same.
  expect(again).toHaveLength(all);
  expect(again.filter(([, , copies]) => copies).length).toBeGreaterThan(2);
  await opened();
});

it("gives a frame that cannot use the ones before it the samples it needs on its own", async () => {
  const stage = await open();
  pieces = { every: 1, count: 1 };
  // A camera of the drawing by its number: where it looks is not known here.
  await stage.frame({ ...spec, samples: 2, swift: true }, 0, 1000).result;
  await stage.frame({ ...spec, samples: 40, swift: true }, 1, 1000).result;
  const wanted = vi.mocked(CardTracer.prototype.sample).mock.calls.map((c) => c[5]);
  expect(wanted.slice(-2)).toEqual([16, 40]);
});

it("makes the first frame of a take several times, so that it is as clean as the ones after it", async () => {
  const stage = await open();
  pieces = { every: 1, count: 1 };
  const camera: CameraPose = { eye: [0, 0, 0], target: [0, 1, 0], up: [0, 0, 1], fov: 1 };
  const swift = { ...spec, camera, samples: 2, swift: true };
  const calls = () => vi.mocked(CardTracer.prototype.sample).mock.calls;
  const made = async (seed: number) => {
    const n = calls().length;
    await stage.frame({ ...swift, seed }, seed, 1000).result;
    // (Without the small trial picture that tells the brightness.)
    return calls()
      .slice(n)
      .filter((c) => c[5] === 2)
      .map((c) => c[3]);
  };
  // As every video begins: the worker may still have the scene of the one before.
  stage.cut();
  const first = await made(1);
  expect(first).toHaveLength(8);
  expect(new Set(first.map((seed) => seed % 16)).size).toBe(8);
  expect(first.at(-1)).toBe(1);
  expect(await made(2)).toEqual([2]);
  // The first one after a cut has nothing before it either; the second has.
  stage.cut();
  expect(await made(3)).toHaveLength(8);
  expect(await made(4)).toEqual([4]);
});

it("finishes a frame that takes longer than a silent card is waited for, and gives up one that is silent", async () => {
  const stage = await open();
  vi.useFakeTimers();
  // 110 s, as a frame of 256 samples at 1920 x 1080.
  pieces = { every: 500, count: 220 };
  const long = stage.frame(spec, 7, 1000).result;
  await vi.advanceTimersByTimeAsync(111_000);
  expect((await long).timestamp).toBe(7);
  expect(terminate).not.toHaveBeenCalled();
  // A card that hangs gives nothing back.
  pieces = { every: 600_000, count: 1 };
  const silent = stage.frame(spec, 8, 1000).result;
  const refused = expect(silent).rejects.toBeInstanceOf(CardUnavailable);
  await vi.advanceTimersByTimeAsync(19_000);
  expect(terminate).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(3_000);
  await refused;
  expect(terminate).toHaveBeenCalledTimes(1);
});
