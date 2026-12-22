// How long a render will take: from what earlier renders of this session took, else from a short test of how
// fast this computer traces now, on as many workers as a render would have.
import {
  defaultRenderWorkers,
  Render3dError,
  type Render3dOptions,
  type RenderWorkerMessage,
  type RenderWorkerRequest,
} from "./render3d.ts";

/** The parts of the options that make a worker. */
export type WorkerOptions = Pick<Render3dOptions, "createWorker" | "workerUrl">;

export function newWorker(o: WorkerOptions): Worker {
  const custom = o.workerUrl;
  // The literal form, so bundlers emit the worker (see `client.ts`).
  return (
    o.createWorker?.() ??
    (custom === undefined
      ? new Worker(new URL("./renderWorker.ts", import.meta.url), { type: "module", name: "bidcad-render" })
      : new Worker(custom, { type: "module", name: "bidcad-render" }))
  );
}

export function loading(wasmUrl: string | URL | undefined, module?: WebAssembly.Module): RenderWorkerRequest {
  return {
    type: "load",
    ...(module !== undefined ? { module } : {}),
    ...(wasmUrl !== undefined ? { wasmUrl: String(wasmUrl) } : {}),
  };
}

/** What things cost here, in ms of one worker. */
interface Costs {
  /** Making the scene ready, per triangle. */
  building: number;
  /** One sample of one pixel, as `work` counts them. */
  tracing: number;
  /** Cleaning and writing, per pixel. */
  finishing: number;
}

/** From the renders of this session, the last one counts. */
let known: Partial<Costs> = {};

/** Remember what a render took. */
export function learn(costs: Partial<Costs>): void {
  known = { ...known, ...costs };
}

/** Forget it (tests; another computer never needs it). */
export function forgetRenderSpeed(): void {
  known = {};
  tested = null;
}

/** What a furnished house costs, in paths of the test (measured outside and in a room). */
const HOUSE: Costs = { building: 0.11, tracing: 1.1, finishing: 0.25 };
/** The sketch and the light that is remembered cost as much as so many samples, whatever the size; pictures of
 * fewer samples than the second number have neither. */
const ONCE = 1_300_000;
const LEAST = 345_600;
/** From this sample on clean parts of the picture get no more: the share that is still taken. */
const SURE_SAMPLES = 16;
const STILL_NOISY = 0.7;

/** What a picture costs, in samples of one pixel. */
export function work(pixels: number, samples: number): number {
  const taken = Math.min(samples, SURE_SAMPLES) + STILL_NOISY * Math.max(0, samples - SURE_SAMPLES);
  return pixels * taken + (pixels * samples >= LEAST ? ONCE : 0);
}
/** Triangles of a drawing that does not say, and the time to start the workers, ms. */
const TRIANGLES = 300_000;
const STARTING_MS = 400;
const TEST_MS = 250;
/** The computer may have more or less to do by then, ms. */
const TEST_KEEPS_MS = 60_000;

let tested: { at: number; workers: number; path: number } | null = null;

export interface RenderEstimateOptions extends WorkerOptions, Pick<Render3dOptions, "wasmUrl" | "workers"> {
  width: number;
  height: number;
  samples: number;
  /** Of the model, when known. */
  triangles?: number;
}

export interface RenderEstimate {
  totalMs: number;
  preparingMs: number;
  tracingMs: number;
  finishingMs: number;
  /** `true`: from renders made in this session; `false`: from a test, for a house like most. */
  fromRenders: boolean;
}

/** ms of one worker for a path of the test. */
async function test(o: RenderEstimateOptions, workers: number): Promise<number> {
  const now = performance.now();
  if (tested && tested.workers === workers && now - tested.at < TEST_KEEPS_MS) return tested.path;
  const made: Worker[] = [];
  const run = (module?: WebAssembly.Module) => {
    const worker = newWorker(o);
    made.push(worker);
    let ready: (m: WebAssembly.Module | undefined) => void = () => undefined;
    const loaded = new Promise<WebAssembly.Module | undefined>((resolve) => {
      ready = resolve;
    });
    const speed = new Promise<number>((resolve, reject) => {
      worker.onmessage = (e: MessageEvent<RenderWorkerMessage>) => {
        const m = e.data;
        if (m.type === "loaded") ready(m.module);
        else if (m.type === "speed") resolve(m.ms / Math.max(1, m.paths));
        else if (m.type === "crash" || m.type === "refused") reject(new Render3dError("crashed", m.message));
      };
      worker.onerror = (e) => {
        e.preventDefault();
        reject(new Render3dError("crashed", e.message || "The render worker could not be loaded."));
      };
    });
    worker.postMessage(loading(o.wasmUrl, module));
    return { worker, loaded, speed };
  };
  try {
    const first = run();
    const module = await Promise.race([first.loaded, first.speed.then(() => undefined)]);
    const all = [first, ...Array.from({ length: workers - 1 }, () => run(module))];
    await Promise.race([Promise.all(all.map((w) => w.loaded)), Promise.all(all.map((w) => w.speed))]);
    // All at once, as in a render: they share the memory and the cores.
    const message: RenderWorkerRequest = { type: "measure", ms: TEST_MS };
    for (const w of all) w.worker.postMessage(message);
    const costs = await Promise.all(all.map((w) => w.speed));
    // Together they do the sum of what each does.
    const path = workers / costs.reduce((sum, c) => sum + 1 / c, 0);
    tested = { at: performance.now(), workers, path };
    return path;
  } finally {
    for (const w of made) w.terminate();
  }
}

/**
 * How long a render of this size and quality will take here. The first time it tests the computer for a
 * moment; after a render of the session it knows from that one, at once.
 */
export async function estimateRender3d(o: RenderEstimateOptions): Promise<RenderEstimate> {
  const pixels = o.width * o.height;
  if (!(pixels >= 1 && o.samples >= 1 && Number.isFinite(pixels * o.samples)))
    throw new Render3dError("bad-params", "The size and the samples must be at least 1.");
  const workers = Math.min(32, Math.max(1, Math.round(o.workers ?? defaultRenderWorkers())));
  const { building, tracing, finishing } = known;
  const fromRenders = building !== undefined && tracing !== undefined && finishing !== undefined;
  let costs: Costs;
  if (fromRenders) costs = { building, tracing, finishing };
  else {
    const path = await test(o, workers);
    costs = {
      building: HOUSE.building * path,
      tracing: HOUSE.tracing * path,
      finishing: HOUSE.finishing * path,
      ...known,
    };
  }
  const preparingMs = STARTING_MS + (o.triangles ?? TRIANGLES) * costs.building;
  const tracingMs = (work(pixels, o.samples) * costs.tracing) / workers;
  const finishingMs = pixels * costs.finishing;
  return { totalMs: preparingMs + tracingMs + finishingMs, preparingMs, tracingMs, finishingMs, fromRenders };
}
