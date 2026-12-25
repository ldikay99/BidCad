// The darkroom's worker: finished pictures keep their light here, and become pictures again whenever their
// grade changes (`crates/raytrace/src/finish`), on the graphics card when there is one.
import init, {
  Darkroom,
  FinishPlan,
  finishRecipe,
  finishSource,
  LightShrink,
  LightStrips,
} from "#wasm-render";
import { Aside, sweepAside } from "../aside.ts";
import { jpegWithDpi, pngFile, pngStream } from "../png.ts";
import type { CardFinish } from "./cardFinish.ts";
import type { DarkroomReply, DarkroomRequest, FileOptions } from "./messages.ts";

interface Scope {
  onmessage: ((e: { data: DarkroomRequest }) => void) | null;
  postMessage(message: DarkroomReply, transfer?: Transferable[]): void;
}
const scope = globalThis as unknown as Scope;
const post = (m: DarkroomReply, transfer: Transferable[] = []) => scope.postMessage(m, transfer);

interface Kept {
  width: number;
  height: number;
  /** In memory, or put aside: then a few rows are taken at a time. */
  light: Uint8Array<ArrayBuffer> | Aside;
  /** On the processor; made when it is needed. */
  room: Darkroom | null;
  small: Smaller | null;
  /** As large as it is seen, for a processor that has to keep up. */
  seen: Smaller | null;
}
interface Smaller {
  side: number;
  room: Darkroom;
}
const pictures = new Map<number, Kept>();
let card: CardFinish | null = null;
/** Times the card failed: twice, and the processor does all. */
let failures = 0;

async function onCard(): Promise<CardFinish | null> {
  if (card !== null && !card.alive) {
    card.close();
    card = null;
    failures += 1;
  }
  if (card !== null || failures > 1) return card;
  try {
    const { CardFinish } = await import("./cardFinish.ts");
    card = await CardFinish.open({ FinishPlan, finishRecipe }, finishSource);
  } catch {
    failures = 2;
  }
  return card;
}

const kept = (picture: number): Kept => {
  const k = pictures.get(picture);
  if (!k) throw new Error("The light of this picture is no longer kept.");
  return k;
};

const room = (k: Kept, light: Uint8Array): Darkroom => {
  k.room ??= new Darkroom(k.width, k.height, light);
  return k.room;
};

/** Rows taken at once of a light that was put aside. */
const ROWS = 128;
/** Longest side that such a picture is shown with. */
const SHOWN = 2048;

async function* strips(k: Kept, light: Aside): AsyncGenerator<Uint8Array<ArrayBuffer>> {
  const row = k.width * 8;
  for (let y = 0; y < k.height; y += ROWS) yield await light.read(y * row, ROWS * row);
}

const bitmap = (rgba: Uint8ClampedArray, width: number, height: number) =>
  createImageBitmap(new ImageData(new Uint8ClampedArray(rgba), width, height));

async function show(m: DarkroomRequest & { type: "show" }): Promise<void> {
  const k = kept(m.picture);
  let image: ImageBitmap | null = null;
  const on = k.light instanceof Aside ? null : await onCard();
  if (on !== null && !(k.light instanceof Aside)) {
    try {
      image = await on.picture(k.light, k.width, k.height, m.grade, m.seed);
    } catch {
      failures += 1;
      on.close();
      card = null;
    }
  }
  if (image === null) {
    // In steps, so that a window that is made larger does not ask for a new one all the time.
    const asked = Math.ceil(m.side / 256) * 256;
    const side = k.light instanceof Aside ? Math.min(asked || SHOWN, SHOWN) : asked;
    const less = side > 0 && side < Math.max(k.width, k.height);
    const from = less || k.light instanceof Aside ? await smaller(k, "seen", side) : room(k, k.light);
    image = await bitmap(from.picture(m.grade, m.seed), from.width, from.height);
  }
  post({ type: "images", id: m.id, images: [image] }, [image]);
}

/** A smaller copy, made when the last one had another size. */
async function smaller(k: Kept, as: "small" | "seen", side: number): Promise<Darkroom> {
  const had = k[as];
  if (had?.side === side) return had.room;
  had?.room.free();
  k[as] = null;
  let made: Darkroom;
  if (k.light instanceof Aside) {
    const less = new LightShrink(k.width, k.height, side);
    for await (const rows of strips(k, k.light)) less.add(rows);
    made = less.finish();
  } else {
    // (Straight from the light when the large one is not there: it is thrown away again.)
    const whole = k.room ?? new Darkroom(k.width, k.height, k.light);
    made = whole.smaller(side);
    if (k.room === null) whole.free();
  }
  k[as] = { side, room: made };
  return made;
}

/** The picture a few rows at a time; `deep`: 16 bits. Transparent rows of 8 bits are both. */
async function* rows(
  k: Kept,
  light: Aside,
  grade: string,
  seed: number,
  alpha: boolean,
  deep: boolean,
): AsyncGenerator<Uint8ClampedArray | Uint16Array> {
  const both = alpha && !deep;
  const made = (both ? [false, true] : [deep]).map((deep) => ({
    deep,
    from: new LightStrips(k.width, k.height, alpha),
  }));
  try {
    if (LightStrips.surveys(grade))
      for await (const l of strips(k, light)) for (const { from } of made) from.survey(l);
    for await (const l of strips(k, light)) {
      const [a, solid] = made.map(({ from, deep }) =>
        deep ? from.deep(l, grade, seed) : from.picture(l, grade, seed),
      );
      if (a === undefined) return;
      yield solid === undefined ? a : withSolid(a as Uint8ClampedArray, solid as Uint16Array);
    }
  } finally {
    for (const { from } of made) from.free();
  }
}

/** Eight bits with how solid each pixel is. */
function withSolid(pixels: Uint8ClampedArray, deep: Uint16Array): Uint8ClampedArray {
  for (let i = 3; i < pixels.length; i += 4) pixels[i] = (deep[i] ?? 0) / 257;
  return pixels;
}

function canvasOf(width: number, height: number, alpha: boolean) {
  const canvas = new OffscreenCanvas(width, height);
  const context = canvas.getContext("2d", { alpha });
  if (!context)
    throw new Error(`This browser cannot write ${width} x ${height} pixels in this format: PNG can.`);
  return { canvas, context };
}

/** JPEG and WebP are written by the browser. */
async function written(canvas: OffscreenCanvas, o: FileOptions): Promise<Blob> {
  const type = o.format === "jpeg" ? "image/jpeg" : "image/webp";
  const quality = Math.min(100, Math.max(1, o.quality ?? 90)) / 100;
  const blob = await canvas.convertToBlob({ type, quality });
  // A browser that cannot write the kind makes a PNG of it without a word.
  if (blob.type !== type) throw new Error("This browser cannot write files of this kind and size: PNG can.");
  return o.dpi && o.format === "jpeg" ? await jpegWithDpi(blob, Math.round(o.dpi)) : blob;
}

async function file(k: Kept, grade: string, seed: number, o: FileOptions): Promise<Blob> {
  const { width, height, light } = k;
  const alpha = o.transparent === true && o.format !== "jpeg";
  const dpi = o.dpi ? { dpi: Math.round(o.dpi) } : {};
  const png = o.format === "png" || o.format === "png16";
  const deep = o.format === "png16";
  if (light instanceof Aside) {
    const source = rows(k, light, grade, seed, alpha, deep);
    if (png) {
      const next = async () => {
        const r = await source.next();
        return r.done ? null : r.value;
      };
      return await pngStream({ width, height, alpha, deep, ...dpi }, next);
    }
    const { canvas, context } = canvasOf(width, height, alpha);
    let y = 0;
    for await (const pixels of source) {
      const n = pixels.length / (4 * width);
      if (n === 0) continue;
      context.putImageData(new ImageData(new Uint8ClampedArray(pixels), width, n), 0, y);
      y += n;
    }
    return await written(canvas, o);
  }
  const from = alpha ? room(k, light).cutOut() : room(k, light);
  try {
    if (deep) return await pngFile({ width, height, pixels: from.deep(grade, seed), alpha, ...dpi });
    const pixels = new Uint8ClampedArray(from.picture(grade, seed));
    if (alpha) withSolid(pixels, from.deep(grade, seed));
    if (png) return await pngFile({ width, height, pixels, alpha, ...dpi });
    const { canvas, context } = canvasOf(width, height, alpha);
    context.putImageData(new ImageData(pixels, width, height), 0, 0);
    return await written(canvas, o);
  } finally {
    if (alpha) from.free();
  }
}

/** Nothing of it is in memory any more. */
function empty(k: Kept): void {
  for (const r of [k.room, k.small?.room, k.seen?.room]) r?.free();
  [k.room, k.small, k.seen] = [null, null, null];
}

async function handle(m: DarkroomRequest): Promise<void> {
  switch (m.type) {
    case "load": {
      const url = m.wasmUrl ?? new URL("../../wasm/bidcad_wasm_render_bg.wasm", import.meta.url).href;
      await init({ module_or_path: url });
      if (!m.card) failures = 2;
      void sweepAside();
      const on = await onCard();
      post({ type: "loaded", card: on?.name ?? "" });
      break;
    }
    case "open":
      pictures.set(m.picture, {
        width: m.width,
        height: m.height,
        light: m.light instanceof ArrayBuffer ? new Uint8Array(m.light) : await Aside.take(m.light),
        room: null,
        small: null,
        seen: null,
      });
      break;
    case "close": {
      const k = pictures.get(m.picture);
      pictures.delete(m.picture);
      if (k) empty(k);
      if (k?.light instanceof Aside) await k.light.drop();
      break;
    }
    case "aside": {
      const k = pictures.get(m.picture);
      if (!k || k.light instanceof Aside) break;
      const to = await Aside.open();
      to.append(k.light);
      empty(k);
      k.light = to;
      break;
    }
    case "show":
      await show(m);
      break;
    case "small": {
      const s = await smaller(kept(m.picture), "small", m.side);
      const images = await Promise.all(m.grades.map((g) => bitmap(s.picture(g, 1), s.width, s.height)));
      post({ type: "images", id: m.id, images }, images);
      break;
    }
    case "automatic":
      post({
        type: "text",
        id: m.id,
        text: (await smaller(kept(m.picture), "small", 256)).automatic(m.grade),
      });
      break;
    case "file": {
      const k = kept(m.picture);
      post({ type: "file", id: m.id, blob: await file(k, m.grade, m.seed, m.options) });
      break;
    }
  }
}

const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

// One after the other. Of several pictures asked for while one is made, only the newest is worth making.
let last: Promise<void> = Promise.resolve();
const newest = new Map<string, number>();
scope.onmessage = ({ data: m }) => {
  if (m.type === "show") newest.set(m.place, m.id);
  last = last
    .then(() => {
      if (m.type === "show" && newest.get(m.place) !== m.id)
        return post({ type: "images", id: m.id, images: [] });
      return handle(m);
    })
    .catch((e: unknown) => {
      if (m.type === "load" || e instanceof WebAssembly.RuntimeError)
        post({ type: "refused", message: text(e) });
      else if ("id" in m) post({ type: "failed", id: m.id, message: text(e) });
    });
};
