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

/** The rows, each less the one above (a render compresses well that way). */
function* rows(p: PngPicture): Generator<Uint8Array<ArrayBuffer>> {
  const { width, height, pixels } = p;
  const deep = pixels instanceof Uint16Array;
  const channels = p.alpha ? 4 : 3;
  const stride = width * channels * (deep ? 2 : 1) + 1;
  const batch = 64;
  for (let y0 = 0; y0 < height; y0 += batch) {
    const n = Math.min(batch, height - y0);
    const out = new Uint8Array(stride * n);
    for (let row = 0; row < n; row++) {
      let to = row * stride;
      let from = (y0 + row) * width * 4;
      out[to++] = 2;
      for (let x = 0; x < width; x++, from += 4) {
        for (let c = 0; c < channels; c++) {
          const v = pixels[from + c] ?? 0;
          const above = y0 + row === 0 ? 0 : (pixels[from + c - width * 4] ?? 0);
          if (deep) out[to++] = (v >> 8) - (above >> 8);
          out[to++] = v - above;
        }
      }
    }
    yield out;
  }
}

/** Opaque, 8 bits. */
export const encodePng = (pixels: Uint8ClampedArray, width: number, height: number): Promise<Blob> =>
  pngFile({ width, height, pixels });

export async function pngFile(p: PngPicture): Promise<Blob> {
  const { width, height } = p;
  const source = rows(p);
  const raw = new ReadableStream<Uint8Array<ArrayBuffer>>({
    pull(controller) {
      const next = source.next();
      if (next.done) controller.close();
      else controller.enqueue(next.value);
    },
  });
  const packed = await new Response(raw.pipeThrough(new CompressionStream("deflate"))).arrayBuffer();
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header.set([p.pixels instanceof Uint16Array ? 16 : 8, p.alpha ? 6 : 2, 0, 0, 0], 8);
  const size = new Uint8Array(9);
  if (p.dpi) {
    const perMetre = Math.round(p.dpi / 0.0254);
    new DataView(size.buffer).setUint32(0, perMetre);
    new DataView(size.buffer).setUint32(4, perMetre);
    size[8] = 1;
  }
  const parts = [
    SIGNATURE,
    ...chunk("IHDR", header),
    ...chunk("sRGB", new Uint8Array(1)),
    ...(p.dpi ? chunk("pHYs", size) : []),
    ...chunk("IDAT", new Uint8Array(packed)),
    ...chunk("IEND", new Uint8Array(0)),
  ];
  return new Blob(parts, { type: "image/png" });
}

/** A JPEG file of a browser with its size in print: dots per inch, in the header every one of them writes. */
export async function jpegWithDpi(file: Blob, dpi: number): Promise<Blob> {
  const head = new Uint8Array(await file.slice(0, 18).arrayBuffer());
  const jfif = head[2] === 0xff && head[3] === 0xe0 && head[6] === 0x4a && head[7] === 0x46;
  if (!jfif) return file;
  head[13] = 1;
  new DataView(head.buffer).setUint16(14, dpi);
  new DataView(head.buffer).setUint16(16, dpi);
  return new Blob([head, file.slice(18)], { type: file.type });
}
