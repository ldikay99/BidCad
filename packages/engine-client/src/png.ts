// A PNG file from RGBA pixels, exactly as they are: a canvas has size limits that depend on the
// browser (and may change pixels where fingerprinting is resisted). Runs in workers.
import { crc32 } from "./zip.ts";

const SIGNATURE = Uint8Array.of(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a);

function chunk(type: string, data: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer>[] {
  const head = new Uint8Array(8);
  new DataView(head.buffer).setUint32(0, data.length);
  for (let i = 0; i < 4; i++) head[4 + i] = type.charCodeAt(i);
  const tail = new Uint8Array(4);
  new DataView(tail.buffer).setUint32(0, crc32(head.subarray(4), data));
  return [head, data, tail];
}

export interface PngPicture {
  width: number;
  height: number;
  /** Four numbers a pixel: bytes, or up to 65535 for a file of 16 bits. */
  pixels: Uint8ClampedArray | Uint16Array;
  /** Keep the fourth: how solid a pixel is. */
  alpha?: boolean;
  /** Dots per inch, for printing. */
  dpi?: number;
}

/** Rows of pixels for a file, each less the one above (a render compresses well that way). */
class Rows {
  readonly #width: number;
  readonly #channels: number;
  /** The last row that came. */
  #above: Uint8ClampedArray | Uint16Array | null = null;

  constructor(width: number, alpha: boolean) {
    this.#width = width;
    this.#channels = alpha ? 4 : 3;
  }

  next(pixels: Uint8ClampedArray | Uint16Array): Uint8Array<ArrayBuffer> {
    const width = this.#width;
    const channels = this.#channels;
    const deep = pixels instanceof Uint16Array;
    const line = width * 4;
    const n = pixels.length / line;
    const stride = width * channels * (deep ? 2 : 1) + 1;
    const out = new Uint8Array(stride * n);
    let above: Uint8ClampedArray | Uint16Array = this.#above ?? new Uint8ClampedArray(line);
    let to = 0;
    for (let row = 0; row < n; row++) {
      const own = pixels.subarray(row * line, (row + 1) * line);
      out[to++] = 2;
      for (let from = 0; from < line; from += 4) {
        for (let c = 0; c < channels; c++) {
          const v = own[from + c] ?? 0;
          const a = above[from + c] ?? 0;
          if (deep) out[to++] = (v >> 8) - (a >> 8);
          out[to++] = v - a;
        }
      }
      above = own;
    }
    this.#above = above.slice();
    return out;
  }
}

/** Opaque, 8 bits. */
export const encodePng = (pixels: Uint8ClampedArray, width: number, height: number): Promise<Blob> =>
  pngFile({ width, height, pixels });

/** Rows in one piece of work: a picture that is all there is not copied whole. */
const BATCH = 64;

export function pngFile({ pixels, ...p }: PngPicture): Promise<Blob> {
  const batch = BATCH * p.width * 4;
  let at = 0;
  const next = () => {
    if (at >= pixels.length) return null;
    at += batch;
    return pixels.subarray(at - batch, at);
  };
  return pngStream({ ...p, deep: pixels instanceof Uint16Array }, next);
}

/** Packed bytes that are handed to the browser at once: it keeps large files on the disk. */
const PIECE = 1 << 24;

/** Dots per inch as PNG says them: so many a metre, both ways. */
function printSize(dpi: number): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(9);
  const perMetre = Math.round(dpi / 0.0254);
  new DataView(out.buffer).setUint32(0, perMetre);
  new DataView(out.buffer).setUint32(4, perMetre);
  out[8] = 1;
  return out;
}

/**
 * A file whose pixels come a few rows at a time, from the top, until `next` says `null`: neither the picture nor
 * the file is ever whole in memory.
 */
export async function pngStream(
  p: Omit<PngPicture, "pixels"> & { deep?: boolean },
  next: () => Promise<Uint8ClampedArray | Uint16Array | null> | Uint8ClampedArray | Uint16Array | null,
): Promise<Blob> {
  const { width, height } = p;
  const rows = new Rows(width, p.alpha === true);
  let given = 0;
  const raw = new ReadableStream<Uint8Array<ArrayBuffer>>({
    async pull(controller) {
      for (;;) {
        const pixels = await next();
        if (pixels === null) {
          // A file with rows missing would be opened by some programs and not by others.
          if (given !== width * height * 4) controller.error(new Error("The picture has rows missing."));
          else controller.close();
          return;
        }
        given += pixels.length;
        if (pixels.length === 0) continue;
        controller.enqueue(rows.next(pixels));
        return;
      }
    },
  });
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header.set([p.deep ? 16 : 8, p.alpha ? 6 : 2, 0, 0, 0], 8);
  const parts: BlobPart[] = [
    SIGNATURE,
    ...chunk("IHDR", header),
    ...chunk("sRGB", new Uint8Array(1)),
    ...(p.dpi ? chunk("pHYs", printSize(p.dpi)) : []),
  ];
  let waiting: Uint8Array<ArrayBuffer>[] = [];
  let bytes = 0;
  const flush = () => {
    const all = new Uint8Array(bytes);
    let at = 0;
    for (const w of waiting) {
      all.set(w, at);
      at += w.length;
    }
    const piece = chunk("IDAT", all);
    parts.push(...(bytes < PIECE ? piece : [new Blob(piece)]));
    waiting = [];
    bytes = 0;
  };
  const packed = raw.pipeThrough(new CompressionStream("deflate")).getReader();
  for (let r = await packed.read(); !r.done; r = await packed.read()) {
    waiting.push(r.value);
    bytes += r.value.length;
    if (bytes >= PIECE) flush();
  }
  if (bytes > 0) flush();
  parts.push(...chunk("IEND", new Uint8Array(0)));
  return new Blob(parts, { type: "image/png" });
}

const PNG_HEAD = 33;

/** A finished PNG or JPEG file with its size in print, dots per inch. Another kind has no place for it. */
export async function withDpi(file: Blob, dpi: number): Promise<Blob> {
  const head = new Uint8Array(await file.slice(0, PNG_HEAD).arrayBuffer());
  const { type } = file;
  if (SIGNATURE.every((b, i) => head[i] === b))
    return new Blob([head, ...chunk("pHYs", printSize(dpi)), file.slice(PNG_HEAD)], { type });
  if (head[0] !== 0xff || head[1] !== 0xd8) return file;
  // The header of JFIF says it; browsers that write none get one.
  const jfif = head[2] === 0xff && head[3] === 0xe0 && head[6] === 0x4a && head[7] === 0x46;
  const first = jfif
    ? head.slice(0, 18)
    : Uint8Array.of(0xff, 0xd8, 0xff, 0xe0, 0, 16, 0x4a, 0x46, 0x49, 0x46, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0);
  first[13] = 1;
  new DataView(first.buffer).setUint16(14, dpi);
  new DataView(first.buffer).setUint16(16, dpi);
  return new Blob([first, file.slice(jfif ? 18 : 2)], { type });
}
