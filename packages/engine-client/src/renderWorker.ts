// The workers of realistic renders (`render3d.ts`), with the path tracer's own wasm module: loaded only when
// the first picture is made. One makes the scene ready and leaves; one says what to do and keeps the picture
// (merges the parts, makes previews and the file); the others trace.
import init, {
  materialPicture,
  PathTracer,
  PictureMaker,
  PreparedScene,
  RenderOptions,
  SpeedTest,
} from "#wasm-render";
import { Aside } from "./aside.ts";
import { encodePng, pngStream } from "./png.ts";
import type { RenderWorkerMessage, RenderWorkerRequest, TraceOptions } from "./render3d.ts";

interface Scope {
  onmessage: ((e: MessageEvent) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
}

/** Previews are cleaned of grain when it takes less than this, ms; with grain they need some samples. */
const QUICK_MS = 1200;
const GRAINY_SAMPLES = 4;

const scope = globalThis as unknown as Scope;
let tracer: PathTracer | null = null;
let picture: PictureMaker | null = null;
/** What cleaning a picture takes here, ms per pixel (0: not known yet), and how many the last one had. */
let cleaning = 0;
let shown = 0;
/** Rows of a picture made in parts that are done, until all are. */
let done: Aside | null = null;
/** Bytes of a pixel there, and of its light. */
const RAW = 16;
const LIGHT = 8;
/** Rows that become the picture at once. */
const ROWS = 128;

const post = (message: RenderWorkerMessage, transfer: Transferable[] = []) =>
  scope.postMessage(message, transfer);

/** A copy that owns its memory (never a view of the wasm heap). */
const own = (b: Uint8Array | Uint8ClampedArray): ArrayBuffer =>
  b.buffer instanceof ArrayBuffer && b.byteLength === b.buffer.byteLength ? b.buffer : b.slice().buffer;

/** Bytes that the module reads and writes in place. */
const shared = (memory: ArrayBufferLike) => {
  const all = new Uint8Array(memory);
  return {
    read(at: number, into: Uint8Array): boolean {
      if (at + into.length > all.length) return false;
      into.set(all.subarray(at, at + into.length));
      return true;
    },
    write: (at: number, bytes: Uint8Array) => all.set(bytes, at),
  };
};

const settings = (options: TraceOptions): RenderOptions => Object.assign(new RenderOptions(), options);

/** A bitmap with a longest side of `side` pixels at most; `null` where the browser cannot make it. */
async function bitmap(
  rgba: Uint8ClampedArray,
  w: number,
  h: number,
  size: { width: number; height: number },
  side: number,
): Promise<ImageBitmap | null> {
  try {
    const data = new ImageData(new Uint8ClampedArray(own(rgba)), w, h);
    const k = Math.min(1, side / Math.max(size.width, size.height));
    const width = Math.max(1, Math.round(size.width * k));
    const height = Math.max(1, Math.round(size.height * k));
    if (width === w && height === h) return await createImageBitmap(data);
    return await createImageBitmap(data, {
      resizeWidth: width,
      resizeHeight: height,
      resizeQuality: "medium",
    });
  } catch {
    return null;
  }
}

/** The path tracer, compiled once for all workers of a render. */
async function load(m: { module?: WebAssembly.Module; wasmUrl?: string }): Promise<void> {
  let module = m.module;
  if (!module) {
    const url = m.wasmUrl ?? new URL("../wasm/bidcad_wasm_render_bg.wasm", import.meta.url).href;
    const file = await fetch(url);
    if (!file.ok) throw new Error(`The renderer could not be loaded (${file.status}).`);
    try {
      module = await WebAssembly.compile(await file.arrayBuffer());
    } catch {
      // Every browser that can show the drawing has them (Safari since 16.4).
      post({
        type: "refused",
        message: "This browser lacks the vector instructions that renders need: update it.",
      });
      return;
    }
  }
  await init({ module_or_path: module });
  post({ type: "loaded", ...(m.module ? {} : { module }) });
}

/** Put aside what is finished: the module has no room for all of the picture. */
async function putAside(maker: PictureMaker): Promise<void> {
  const rows = maker.finished();
  if (rows.length === 0) return;
  done ??= await Aside.open();
  done.append(new Uint8Array(own(rows)));
}

/** The file of a picture made in parts, and its light when it is asked for. */
async function join(maker: PictureMaker, keep: boolean): Promise<{ blob: Blob; light: Aside | null }> {
  const { width, height } = maker;
  maker.settle();
  await putAside(maker);
  const all = done;
  if (all === null || all.size !== width * height * RAW) throw new Error("The picture has rows missing.");
  const strip = (y: number) => all.read(y * width * RAW, ROWS * width * RAW);
  if (maker.surveys) for (let y = 0; y < height; y += ROWS) maker.survey(y, await strip(y));
  const light = keep ? await Aside.open() : null;
  let y = 0;
  const blob = await pngStream({ width, height }, async () => {
    if (y >= height) return null;
    const rows = await strip(y);
    light?.append(new Uint8Array(own(maker.rows(y, rows))));
    const pixels = maker.develop(y, rows);
    y += ROWS;
    return pixels;
  });
  if (light !== null && light.size !== width * height * LIGHT) throw new Error("The light has rows missing.");
  await all.drop();
  done = null;
  return { blob, light };
}

async function handle(m: RenderWorkerRequest): Promise<void> {
  switch (m.type) {
    case "load":
      await load(m);
      break;
    case "prepare": {
      let told = 0;
      const listener = {
        progress(share: number) {
          if (share - told < 0.02) return;
          told = share;
          post({ type: "preparing", share });
        },
      };
      const ready = new PreparedScene(new Uint8Array(m.scene), settings(m.options), listener);
      const memory = m.shared ? new SharedArrayBuffer(ready.length) : new ArrayBuffer(ready.length);
      ready.write(shared(memory));
      ready.free();
      post({ type: "prepared", scene: memory }, memory instanceof ArrayBuffer ? [memory] : []);
      break;
    }
    case "open":
      if (m.picture) {
        picture = new PictureMaker(shared(m.scene), settings(m.options));
        if (m.grade !== undefined) picture.setGrade(m.grade);
      } else tracer = new PathTracer(shared(m.scene), settings(m.options));
      post({ type: "open" });
      break;
    case "remember":
      tracer?.remember(new Uint8Array(m.light));
      break;
    case "forget":
      tracer?.forget();
      break;
    case "task": {
      if (!tracer) return;
      const part = own(tracer.work(new Uint8Array(m.task)));
      post({ type: "part", id: m.id, part }, [part]);
      break;
    }
    case "merge":
      picture?.merge(new Uint8Array(m.part));
      break;
    case "next": {
      if (!picture) return;
      const n = m.last ? picture.lastRound() : picture.nextRound();
      await putAside(picture);
      const light = picture.light();
      const { last, large, begun } = picture;
      const tasks = Array.from({ length: n }, (_, i) => ({
        task: large || !picture ? null : own(picture.task(i)),
        share: picture?.share(i) ?? 0,
        brings: picture?.brings(i) ?? 0,
      }));
      const bytes = light ? own(light) : null;
      const move = tasks.flatMap((t) => (t.task ? [t.task] : []));
      post(
        { type: "round", tasks, light: bytes, progress: picture.progress, last, begun, cleaning: large },
        bytes ? [...move, bytes] : move,
      );
      break;
    }
    case "bring": {
      if (!picture) return;
      const task = own(picture.task(m.index));
      post({ type: "brought", id: m.id, task }, [task]);
      break;
    }
    case "preview": {
      if (!picture) return;
      const pixels = shown || picture.width * picture.height;
      // The first one is a sketch: small, so that it says how long the next would take.
      const clean = m.samples === 0 || (cleaning > 0 && cleaning * pixels < QUICK_MS);
      const enough = clean || m.samples >= Math.min(GRAINY_SAMPLES, m.of);
      let image: ImageBitmap | null = null;
      if (enough) {
        const at = performance.now();
        const made = picture.image(clean);
        const size = Math.max(1, made.width * made.height);
        if (clean) cleaning = (performance.now() - at) / size;
        // (In parts it is shown smaller than it is.)
        if (picture.begun > 0) shown = size;
        image = await bitmap(made.take(), made.width, made.height, picture, m.side);
        made.free();
      }
      post({ type: "preview", samples: m.samples, image }, image ? [image] : []);
      break;
    }
    case "grade":
      picture?.setGrade(m.grade);
      break;
    case "finish": {
      if (!picture) return;
      if (picture.begun > 0) {
        const { blob, light } = await join(picture, m.light);
        post({ type: "finish", blob, image: null, light: light?.give() ?? null });
        break;
      }
      const { width, height } = picture;
      const made = picture.image(m.denoise);
      const rgba = made.take();
      const blob = await encodePng(rgba, width, height);
      const image = await bitmap(rgba, width, height, picture, Number.POSITIVE_INFINITY);
      const light = m.light ? own(picture.kept(m.denoise)) : null;
      post({ type: "finish", blob, image, light }, [...(image ? [image] : []), ...(light ? [light] : [])]);
      break;
    }
    case "material": {
      let image: ImageBitmap | null = null;
      try {
        const made = materialPicture(m.material, m.shape, m.side, m.time);
        const size = { width: made.width, height: made.height };
        image = await bitmap(made.take(), size.width, size.height, size, m.side);
        made.free();
      } catch (e) {
        // A material it cannot read has no picture; anything else is a crash.
        if (e instanceof WebAssembly.RuntimeError) throw e;
      }
      post({ type: "material", id: m.id, image }, image ? [image] : []);
      break;
    }
    case "measure": {
      const test = new SpeedTest();
      let paths = 0;
      const from = performance.now();
      while (performance.now() - from < m.ms) paths += test.step();
      post({ type: "speed", paths, ms: performance.now() - from });
      break;
    }
  }
}

/** Refused (a size, an unreadable scene): another worker would say the same. A trap is a crash. */
const refused = (m: RenderWorkerRequest, e: unknown) =>
  (m.type === "prepare" || m.type === "open") && !(e instanceof WebAssembly.RuntimeError);

// One at a time, in order.
let last: Promise<void> = Promise.resolve();
scope.onmessage = (e: MessageEvent<RenderWorkerRequest>) => {
  last = last
    .then(() => handle(e.data))
    .catch((error: unknown) => {
      if (refused(e.data, error))
        post({ type: "refused", message: error instanceof Error ? error.message : String(error) });
      else post({ type: "crash", message: String(error) });
    });
};
