// The darkroom's worker: finished pictures keep their light here, and become pictures again whenever their
// grade changes (`crates/raytrace/src/finish`), on the graphics card when there is one.
import init, { Darkroom, FinishPlan, finishRecipe, finishSource } from "#wasm-render";
import { jpegWithDpi, pngFile } from "../png.ts";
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
  light: Uint8Array<ArrayBuffer>;
  /** On the processor; made when it is needed. */
  room: Darkroom | null;
  small: { side: number; room: Darkroom } | null;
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

const room = (k: Kept): Darkroom => {
  k.room ??= new Darkroom(k.width, k.height, k.light);
  return k.room;
};

const bitmap = (rgba: Uint8ClampedArray, width: number, height: number) =>
  createImageBitmap(new ImageData(new Uint8ClampedArray(rgba), width, height));

async function show(m: DarkroomRequest & { type: "show" }): Promise<void> {
  const k = kept(m.picture);
  let image: ImageBitmap | null = null;
  const on = await onCard();
  if (on !== null) {
    try {
      image = await on.picture(k.light, k.width, k.height, m.grade, m.seed);
    } catch {
      failures += 1;
      on.close();
      card = null;
    }
  }
  image ??= await bitmap(room(k).picture(m.grade, m.seed), k.width, k.height);
  post({ type: "images", id: m.id, images: [image] }, [image]);
}

/** The small copy that previews are made of. */
function small(k: Kept, side: number): Darkroom {
  if (k.small?.side !== side) {
    k.small?.room.free();
    // (Straight from the light when the large one is not there: it is thrown away again.)
    const whole = k.room ?? new Darkroom(k.width, k.height, k.light);
    k.small = { side, room: whole.smaller(side) };
    if (k.room === null) whole.free();
  }
  return k.small.room;
}

async function file(k: Kept, grade: string, seed: number, o: FileOptions): Promise<Blob> {
  const { width, height } = k;
  const alpha = o.transparent === true && o.format !== "jpeg";
  const dpi = o.dpi ? { dpi: Math.round(o.dpi) } : {};
  const from = alpha ? room(k).cutOut() : room(k);
  try {
    if (o.format === "png16")
      return await pngFile({ width, height, pixels: from.deep(grade, seed), alpha, ...dpi });
    const pixels = new Uint8ClampedArray(from.picture(grade, seed));
    if (alpha) {
      const solid = from.deep(grade, seed);
      for (let i = 3; i < pixels.length; i += 4) pixels[i] = (solid[i] ?? 0) / 257;
    }
    if (o.format === "png") return await pngFile({ width, height, pixels, alpha, ...dpi });
    const canvas = new OffscreenCanvas(width, height);
    const context = canvas.getContext("2d", { alpha });
    if (!context) throw new Error("The browser has no canvas of this size.");
    context.putImageData(new ImageData(pixels, width, height), 0, 0);
    const type = o.format === "jpeg" ? "image/jpeg" : "image/webp";
    const quality = Math.min(100, Math.max(1, o.quality ?? 90)) / 100;
    const blob = await canvas.convertToBlob({ type, quality });
    // A browser that cannot write the kind makes a PNG of it without a word.
    if (blob.type !== type) throw new Error("This browser cannot write files of this kind.");
    return dpi.dpi && o.format === "jpeg" ? await jpegWithDpi(blob, dpi.dpi) : blob;
  } finally {
    if (alpha) from.free();
  }
}

async function handle(m: DarkroomRequest): Promise<void> {
  switch (m.type) {
    case "load": {
      const url = m.wasmUrl ?? new URL("../../wasm/bidcad_wasm_render_bg.wasm", import.meta.url).href;
      await init({ module_or_path: url });
      if (!m.card) failures = 2;
      const on = await onCard();
      post({ type: "loaded", card: on?.name ?? "" });
      break;
    }
    case "open":
      pictures.set(m.picture, {
        width: m.width,
        height: m.height,
        light: new Uint8Array(m.light),
        room: null,
        small: null,
      });
      break;
    case "close": {
      const k = pictures.get(m.picture);
      k?.room?.free();
      k?.small?.room.free();
      pictures.delete(m.picture);
      break;
    }
    case "show":
      await show(m);
      break;
    case "small": {
      const s = small(kept(m.picture), m.side);
      const images = await Promise.all(m.grades.map((g) => bitmap(s.picture(g, 1), s.width, s.height)));
      post({ type: "images", id: m.id, images }, images);
      break;
    }
    case "automatic":
      post({ type: "text", id: m.id, text: small(kept(m.picture), 256).automatic(m.grade) });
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
