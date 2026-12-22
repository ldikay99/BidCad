// A PNG file from opaque RGBA pixels, exactly as they are: a canvas has size limits that depend on the
// browser (and may change pixels where fingerprinting is resisted). Runs in the render worker.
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

/** The rows as RGB, each less the one above (a render compresses well that way). */
function* rows(rgba: Uint8ClampedArray, width: number, height: number): Generator<Uint8Array<ArrayBuffer>> {
  const stride = width * 3 + 1;
  const batch = 64;
  for (let y0 = 0; y0 < height; y0 += batch) {
    const n = Math.min(batch, height - y0);
    const out = new Uint8Array(stride * n);
    for (let row = 0; row < n; row++) {
      let to = row * stride;
      let from = (y0 + row) * width * 4;
      out[to++] = 2;
      for (let x = 0; x < width; x++, from += 4) {
        for (let c = 0; c < 3; c++) {
          const above = y0 + row === 0 ? 0 : (rgba[from + c - width * 4] ?? 0);
          out[to++] = (rgba[from + c] ?? 0) - above;
        }
      }
    }
    yield out;
  }
}

export async function encodePng(rgba: Uint8ClampedArray, width: number, height: number): Promise<Blob> {
  const source = rows(rgba, width, height);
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
  // 8 bits, RGB.
  header.set([8, 2, 0, 0, 0], 8);
  const parts = [
    SIGNATURE,
    ...chunk("IHDR", header),
    ...chunk("sRGB", new Uint8Array(1)),
    ...chunk("IDAT", new Uint8Array(packed)),
    ...chunk("IEND", new Uint8Array(0)),
  ];
  return new Blob(parts, { type: "image/png" });
}
