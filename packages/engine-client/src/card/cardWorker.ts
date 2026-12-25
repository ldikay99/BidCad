// The worker of the graphics card's path tracer: one scene, pictures, a live view and video frames
// (`studio.ts`). It has its own small wasm module, which only packs scenes and measures pictures.
import init, { CardScene, CardView, FinishPlan, finishRecipe, kernelSource } from "#wasm-trace";
import { NoCard } from "./device.ts";
import { LiveView } from "./live.ts";
import type { CardReply, CardRequest } from "./messages.ts";
import { Studio, type TraceModule } from "./studio.ts";
import { Cancelled, CardLost } from "./work.ts";

interface Scope {
  onmessage: ((e: MessageEvent<CardRequest>) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
}
const scope = globalThis as unknown as Scope;
const post = (m: CardReply, transfer: Transferable[] = []) => scope.postMessage(m, transfer);

interface Task {
  abort: AbortController;
  stop: boolean;
  grade: string;
  paused: Promise<void> | null;
  resume: () => void;
  /** Settles when the task no longer uses the card. */
  over: Promise<void>;
}

let studio: Studio | null = null;
let live: LiveView | null = null;
const tasks = new Map<number, Task>();

const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** What went wrong with a task: the page decides what to do about it. */
function failed(id: number, e: unknown): void {
  const reason = e instanceof Cancelled ? "cancelled" : e instanceof CardLost ? "card" : "crash";
  post({ type: "failed", id, reason, message: text(e) });
}

async function picture(m: CardRequest & { type: "picture" }): Promise<void> {
  if (!studio) throw new CardLost("the graphics card is not open");
  const on = studio;
  const task = tasks.get(m.id);
  if (!task) return;
  const { width, height } = m.spec;
  const canvas = new OffscreenCanvas(width, height);
  const context = on.canvas(canvas);
  let shown = 0;
  let told = 0;
  let every = 0;
  let wait = m.previewEveryMs;
  const bitmap = async (texture: GPUTexture) => {
    on.show(texture, context);
    const k = Math.min(1, m.previewSize / Math.max(width, height));
    if (k === 1) return canvas.transferToImageBitmap();
    const resize = {
      resizeWidth: Math.max(1, Math.round(width * k)),
      resizeHeight: Math.max(1, Math.round(height * k)),
    };
    return createImageBitmap(canvas, resize);
  };
  const keep = m.keep === true || m.light === true;
  regrade = keep
    ? async (grade) => {
        task.grade = grade;
        const texture = await on.regrade(grade, m.spec.seed);
        if (texture === null) return;
        const image = await bitmap(texture);
        post({ type: "graded", id: m.id, image }, [image]);
      }
    : null;
  const { texture, samples } = await on.picture(m.spec, {
    signal: task.abort.signal,
    grade: () => task.grade,
    keep,
    onPart: (fraction, samples, show) => {
      const now = performance.now();
      if (samples > every || now - told > 200) {
        post({ type: "progress", id: m.id, fraction, samples: samples > every ? samples : null });
        [every, told] = [samples, now];
      }
      const due = m.previewSize > 0 && samples >= (m.previewFrom ?? 1) && now - shown >= wait;
      if (!due && !task.paused && !task.stop) return true;
      return (async () => {
        if (due) {
          const image = await bitmap(await show(m.spec.denoise ?? true));
          post({ type: "preview", id: m.id, samples, image }, [image]);
          shown = performance.now();
          wait *= m.previewSlower ?? 1;
        }
        if (task.paused) await task.paused;
        // Every pixel has one sample at least.
        return !(task.stop && samples > 0);
      })();
    },
  });
  post({ type: "progress", id: m.id, fraction: 1, samples });
  let blob: Blob | null = null;
  if (m.keep !== true) {
    on.show(texture, context);
    blob = await canvas.convertToBlob({ type: "image/png" });
  }
  on.show(texture, context);
  const image = canvas.transferToImageBitmap();
  const light = m.light ? await on.light(width, height) : null;
  post({ type: "picture", id: m.id, samples, blob, image, light }, light ? [image, light] : [image]);
}

/** The light of the picture kept for `grade`, as it is now. */
async function giveLight(id: number): Promise<void> {
  const kept = regrade === null ? null : ((await studio?.keptLight()) ?? null);
  const { width = 0, height = 0, light = null } = kept ?? {};
  post({ type: "light", id, width, height, light }, light ? [light] : []);
}

/** Another grade for the picture on its way or made last, when its light is kept. */
let regrade: ((grade: string) => Promise<void>) | null = null;
/** The newest one asked for, while one is being made. */
let next: string | null = null;
let grading = false;
async function grade(g: string): Promise<void> {
  next = g;
  if (grading) return;
  grading = true;
  try {
    while (next !== null && regrade !== null) {
      const now: string = next;
      next = null;
      await regrade(now);
    }
  } finally {
    grading = false;
  }
}

let screen: { canvas: OffscreenCanvas; context: GPUCanvasContext } | null = null;
async function frame(m: CardRequest & { type: "frame" }): Promise<void> {
  if (!studio) throw new CardLost("the graphics card is not open");
  // A frame of many samples takes long, and the page takes silence for a card that stopped. Only work that the card
  // gives back counts: one that hangs stays silent.
  let told = performance.now();
  const texture = await studio.frame(m.spec, tasks.get(m.id)?.abort.signal, () => {
    const now = performance.now();
    if (now - told < 1000) return;
    told = now;
    post({ type: "progress", id: m.id, fraction: 0, samples: null });
  });
  const { width, height } = m.spec;
  if (!screen || screen.canvas.width !== width || screen.canvas.height !== height) {
    const canvas = new OffscreenCanvas(width, height);
    screen = { canvas, context: studio.canvas(canvas) };
  }
  studio.show(texture, screen.context);
  // The frame stays on the card: the encoder takes it from there.
  const out = new VideoFrame(screen.canvas, {
    timestamp: m.timestamp,
    duration: m.duration,
    alpha: "discard",
  });
  post({ type: "frame", id: m.id, frame: out }, [out as unknown as Transferable]);
}

function begin(id: number, work: () => Promise<void>, grade = ""): void {
  const task: Task = {
    abort: new AbortController(),
    stop: false,
    grade,
    paused: null,
    resume: () => undefined,
    over: Promise.resolve(),
  };
  tasks.set(id, task);
  task.over = work()
    .catch((e: unknown) => failed(id, e))
    .finally(() => tasks.delete(id));
}

async function open(m: CardRequest & { type: "open" }): Promise<void> {
  await init({
    module_or_path: m.wasmUrl ?? new URL("../../wasm/bidcad_wasm_trace_bg.wasm", import.meta.url).href,
  });
  live?.close();
  live = null;
  // The page told the pictures before this scene to end; its place is free once they have.
  await Promise.all([...tasks.values()].map((t) => t.over));
  try {
    if (studio) {
      if (!m.tracks && (await studio.retake(new Uint8Array(m.scene)))) {
        post({ type: "open", card: studio.card.name });
        return;
      }
      // The card has room for one.
      studio.close();
      studio = null;
      screen = null;
    }
    studio = await Studio.open(
      { CardScene, CardView, FinishPlan, finishRecipe, kernelSource } as unknown as TraceModule,
      new Uint8Array(m.scene),
      undefined,
      m.tracks,
    );
  } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) throw e;
    post({ type: "refused", card: e instanceof NoCard || e instanceof CardLost, message: text(e) });
    return;
  }
  post({ type: "open", card: studio.card.name });
}

scope.onmessage = (e) => {
  const m = e.data;
  switch (m.type) {
    case "open":
      open(m).catch((e: unknown) => post({ type: "refused", card: true, message: text(e) }));
      break;
    case "picture":
      begin(m.id, () => picture(m), m.spec.grade);
      break;
    case "frame":
      begin(m.id, () => frame(m));
      break;
    case "light":
      giveLight(m.id).catch((e: unknown) => failed(m.id, e));
      break;
    case "grade":
      grade(m.grade).catch((e: unknown) => failed(m.id, e));
      break;
    case "cut":
      studio?.cut();
      break;
    case "control": {
      const t = tasks.get(m.id);
      if (!t) return;
      if (m.what === "cancel") t.abort.abort();
      if (m.what === "stop") t.stop = true;
      if (m.what === "pause" && !t.paused) {
        t.paused = new Promise((resolve) => {
          t.resume = resolve;
        });
      } else if (m.what !== "pause") {
        t.resume();
        t.paused = null;
      }
      break;
    }
    case "live":
      live?.close();
      live = null;
      if (studio && m.canvas) {
        try {
          const told = (samples: number, ms: number) => post({ type: "live", samples, ms });
          live = new LiveView(studio, m.canvas, m.spec, told, (e) => failed(0, e));
        } catch (e) {
          failed(0, e);
        }
      }
      break;
    case "look":
      if (m.spec) live?.set(m.spec);
      if (m.camera !== undefined) live?.look(m.camera);
      break;
    case "close":
      live?.close();
      studio?.close();
      studio = null;
      break;
  }
};
