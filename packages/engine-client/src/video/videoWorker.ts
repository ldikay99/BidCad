// The worker that makes a video: it draws the 3D view at the exact time of every image (with an engine module
// of its own, so the view of the page stays free), or takes the images the page sends, and encodes them.
import init, { Film } from "#wasm";
import { EncoderFailed, FileFailed, MAX_WAITING, VideoFile } from "./encode.ts";
import {
  FILM_NUMBERS,
  type FilmScene,
  type VideoReply,
  type VideoRequest,
  type VideoSpent,
} from "./messages.ts";
import { shutterAt } from "./shutter.ts";
import { FileSink, type FileStream, MemorySink } from "./sink.ts";

interface Scope {
  onmessage: ((e: MessageEvent<VideoRequest>) => void) | null;
  postMessage(message: unknown, transfer?: Transferable[]): void;
}
const scope = globalThis as unknown as Scope;
const post = (m: VideoReply, transfer: Transferable[] = []) => scope.postMessage(m, transfer);

class Cancelled extends Error {}
class GpuFailed extends Error {}

/**
 * How long an image may take to be complete, ms: the patterns of many materials take a slow computer long. One
 * with something missing never goes into the video.
 */
const LONGEST = 10 * 60_000;

let paused: Promise<void> | null = null;
let resume: () => void = () => undefined;
let cancelled = false;
/** The video ends with the images it has. */
let enough = false;
let file: VideoFile | null = null;
const spent: VideoSpent = { ready: 0, draw: 0, take: 0, wait: 0, all: 0 };
let shown = 0;
let previews = { size: 0, every: 0 };
/** Images from the page that wait, and who waits for one. */
const inbox: { index: number; frame: VideoFrame | ImageBitmap }[] = [];
let arrived: () => void = () => undefined;

/** Let messages in: `await` alone would not. */
const breathe = () =>
  new Promise<void>((resolve) => {
    const c = new MessageChannel();
    c.port1.onmessage = () => {
      c.port1.close();
      resolve();
    };
    c.port2.postMessage(null);
  });

async function check(): Promise<void> {
  if (paused) await paused;
  if (cancelled) throw new Cancelled();
}

async function preview(index: number, image: OffscreenCanvas | VideoFrame | ImageBitmap): Promise<void> {
  const now = performance.now();
  if (previews.size <= 0 || (index > 0 && now - shown < previews.every)) return;
  shown = now;
  const [w, h] =
    "displayWidth" in image ? [image.displayWidth, image.displayHeight] : [image.width, image.height];
  const k = Math.min(1, previews.size / Math.max(w, h));
  const small = await createImageBitmap(image, {
    resizeWidth: Math.max(1, Math.round(w * k)),
    resizeHeight: Math.max(1, Math.round(h * k)),
  });
  post({ type: "preview", index, image: small }, [small]);
}

/** The images of the 3D view, one after the other into `out`. */
async function draw(m: VideoRequest & { type: "open" }, film: FilmScene, out: VideoFile): Promise<void> {
  const poses = new Float64Array(film.poses);
  const canvas = new OffscreenCanvas(m.width, m.height);
  let stage: Film;
  try {
    stage = await Film.open(canvas, new Uint8Array(film.scene), film.look, m.width, m.height, film.gpu ?? "");
  } catch (e) {
    throw new GpuFailed(text(e));
  }
  post({ type: "open", drawn: stage.drawnWith });
  const start = performance.now();
  const begun = () => {
    if (m.measure) post({ type: "begun", at: performance.timeOrigin + performance.now() });
  };
  for (let i = 0; i < m.frames; i++) {
    await check();
    if (enough && i > 0) break;
    const pose = poses.subarray(i * FILM_NUMBERS, (i + 1) * FILM_NUMBERS);
    begun();
    const placed = performance.now();
    const until = shutterAt(poses, i, film.shutter) ?? new Float64Array(0);
    stage.place(pose, until, i === 0 ? 0 : 1 / m.fps);
    for (;;) {
      let complete: boolean;
      try {
        complete = stage.draw();
      } catch (e) {
        throw new GpuFailed(text(e));
      }
      if (complete) break;
      if (performance.now() - placed > LONGEST)
        throw new GpuFailed(`image ${i + 1} is still not complete after ten minutes`);
      await breathe();
      await check();
    }
    // Taken from the canvas before anything else runs: a card clears it after.
    const drawn = performance.now();
    const added = out.add(i, canvas);
    const taken = performance.now();
    if (previews.size > 0 && (i === 0 || performance.now() - shown >= previews.every))
      await preview(i, canvas);
    await added;
    spent[i === 0 ? "ready" : "draw"] += drawn - placed;
    spent.take += taken - drawn;
    spent.wait += performance.now() - taken;
    await breathe();
  }
  begun();
  stage.free();
  spent.all = performance.now() - start;
}

/** The images the page sends, in their order. */
async function receive(m: VideoRequest & { type: "open" }, out: VideoFile): Promise<void> {
  post({ type: "open", drawn: "" });
  for (let i = 0; i < m.frames; i++) {
    while (inbox.length === 0) {
      await check();
      if (enough && i > 0) return;
      await new Promise<void>((resolve) => {
        arrived = resolve;
      });
    }
    await check();
    const next = inbox.shift();
    if (!next) continue;
    await preview(next.index, next.frame);
    await out.add(next.index, next.frame);
    tell();
  }
}

function tell(): void {
  if (!file) return;
  const room = Math.max(0, MAX_WAITING - file.waiting - inbox.length);
  post({ type: "progress", done: file.done, bytes: file.bytes, room });
}

const text = (e: unknown) => {
  if (e instanceof Error) return e.message;
  const m = (e as { message?: unknown } | null)?.message;
  return typeof m === "string" ? m : String(e);
};

async function open(m: VideoRequest & { type: "open" }): Promise<void> {
  previews = { size: m.previewSize, every: m.previewEveryMs };
  if (m.film) {
    const url = m.film.wasmUrl ?? new URL("../../wasm/bidcad_wasm_bg.wasm", import.meta.url).href;
    await init({ module_or_path: url });
  }
  await check();
  const mime = m.encoding.container === "mp4" ? "video/mp4" : "video/webm";
  let sink: FileSink | MemorySink = new MemorySink(mime);
  if (m.file) {
    try {
      sink = new FileSink((await m.file.createWritable()) as unknown as FileStream);
    } catch (e) {
      throw new FileFailed(text(e));
    }
  }
  const out = new VideoFile(m.encoding, m, sink);
  file = out;
  let told = 0;
  out.onDone = () => {
    const now = performance.now();
    if (now - told < 100 && out.done < m.frames) return;
    told = now;
    tell();
  };
  try {
    if (m.film) await draw(m, m.film, out);
    else await receive(m, out);
    const blob = await out.finish();
    post({ type: "done", blob, bytes: out.bytes, frames: out.done, spent });
  } catch (e) {
    await out.abort();
    throw e;
  }
}

function reason(e: unknown): (VideoReply & { type: "failed" })["reason"] {
  if (cancelled || e instanceof Cancelled) return "cancelled";
  if (e instanceof EncoderFailed) return "encoder";
  if (e instanceof FileFailed) return "file";
  return e instanceof GpuFailed ? "gpu" : "crash";
}

scope.onmessage = (e) => {
  const m = e.data;
  if (m.type === "open") {
    open(m).catch((e: unknown) => post({ type: "failed", reason: reason(e), message: text(e) }));
  } else if (m.type === "frame") {
    inbox.push(m);
    arrived();
  } else if (m.what === "pause") {
    paused ??= new Promise((resolve) => {
      resume = resolve;
    });
  } else {
    if (m.what === "cancel") cancelled = true;
    if (m.what === "finish") enough = true;
    paused = null;
    resume();
    arrived();
  }
};
