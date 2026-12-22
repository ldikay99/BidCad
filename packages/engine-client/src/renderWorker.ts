// The worker of realistic renders (`render3d.ts`), with the path tracer's own wasm module: loaded only when
// the first picture is made. One worker of a render keeps the picture (merges tiles, makes previews and the
// file); the others trace.
import init, { PathTracer, RenderOptions } from "#wasm-render";
import { encodePng } from "./png.ts";
import type { RenderWorkerMessage, RenderWorkerRequest } from "./render3d.ts";

interface Scope {
  onmessage: ((e: MessageEvent) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
}

const scope = globalThis as unknown as Scope;
let tracer: PathTracer | null = null;

const post = (message: RenderWorkerMessage, transfer: Transferable[] = []) =>
  scope.postMessage(message, transfer);

/** A copy that owns its memory (never a view of the wasm heap). */
const own = (b: Uint8Array | Uint8ClampedArray): ArrayBuffer =>
  b.buffer instanceof ArrayBuffer && b.byteLength === b.buffer.byteLength ? b.buffer : b.slice().buffer;

/** A bitmap no larger than `side` pixels; `null` where the browser cannot make it. */
async function bitmap(
  rgba: Uint8ClampedArray,
  w: number,
  h: number,
  side: number,
): Promise<ImageBitmap | null> {
  try {
    const data = new ImageData(new Uint8ClampedArray(own(rgba)), w, h);
    const k = Math.min(1, side / Math.max(w, h));
    if (k === 1) return await createImageBitmap(data);
    const size = {
      resizeWidth: Math.max(1, Math.round(w * k)),
      resizeHeight: Math.max(1, Math.round(h * k)),
    };
    return await createImageBitmap(data, { ...size, resizeQuality: "medium" });
  } catch {
    return null;
  }
}

async function handle(m: RenderWorkerRequest): Promise<void> {
  switch (m.type) {
    case "open": {
      await init({
        module_or_path: m.wasmUrl ?? new URL("../wasm/bidcad_wasm_render_bg.wasm", import.meta.url).href,
      });
      post({ type: "loaded" });
      const o = new RenderOptions();
      Object.assign(o, m.options);
      try {
        tracer = new PathTracer(new Uint8Array(m.scene), o);
      } catch (e) {
        // Refused (a size, an unreadable scene): another worker would say the same. A trap is a crash.
        if (e instanceof WebAssembly.RuntimeError) throw e;
        post({ type: "refused", message: e instanceof Error ? e.message : String(e) });
        return;
      }
      const jobs = m.jobs ? tracer.jobs() : new Uint32Array(0);
      post({ type: "open", width: tracer.width, height: tracer.height, jobs });
      break;
    }
    case "tile": {
      if (!tracer) return;
      const [x, y, w, h, first, end] = m.job;
      const part = own(tracer.renderTile(x, y, w, h, first, end));
      post({ type: "tile", id: m.id, part }, [part]);
      break;
    }
    case "merge":
      tracer?.merge(new Uint8Array(m.part));
      break;
    case "preview": {
      if (!tracer) return;
      const { samples, width, height } = tracer;
      const image = await bitmap(tracer.image(false), width, height, m.side);
      post({ type: "preview", samples, image }, image ? [image] : []);
      break;
    }
    case "finish": {
      if (!tracer) return;
      const { samples, width, height } = tracer;
      const rgba = tracer.image(m.denoise);
      const blob = await encodePng(rgba, width, height);
      const image = await bitmap(rgba, width, height, Number.POSITIVE_INFINITY);
      post({ type: "finish", samples, blob, image }, image ? [image] : []);
      break;
    }
  }
}

// One at a time, in order.
let last: Promise<void> = Promise.resolve();
scope.onmessage = (e: MessageEvent<RenderWorkerRequest>) => {
  last = last
    .then(() => handle(e.data))
    .catch((error: unknown) => post({ type: "crash", message: String(error) }));
};
