// The door to the darkroom: what is asked, what comes back, and what happens when its worker stops. And the
// files that it writes.
import { inflateSync } from "node:zlib";
import { describe, expect, it, vi } from "vitest";
import { Aside } from "../src/aside.ts";
import { Darkroom } from "../src/darkroom/darkroom.ts";
import type { DarkroomReply, DarkroomRequest } from "../src/darkroom/messages.ts";
import { pngFile, pngStream, withDpi } from "../src/png.ts";

class Pretend {
  onmessage: ((e: { data: DarkroomReply }) => void) | null = null;
  onerror: ((e: { message: string; preventDefault(): void }) => void) | null = null;
  readonly seen: DarkroomRequest[] = [];
  terminated = false;
  postMessage(m: DarkroomRequest) {
    this.seen.push(m);
  }
  terminate() {
    this.terminated = true;
  }
  say(data: DarkroomReply) {
    this.onmessage?.({ data });
  }
  last() {
    return this.seen.at(-1) as DarkroomRequest & { id: number };
  }
}

function setup() {
  const worker = new Pretend();
  const createWorker = vi.fn(() => worker as unknown as Worker);
  return { worker, createWorker, room: new Darkroom({ createWorker }) };
}
const bitmap = () => ({ close: vi.fn() }) as unknown as ImageBitmap;

describe("Darkroom", () => {
  it("starts with the first picture, and answers in any order", async () => {
    const { worker, createWorker, room } = setup();
    expect(createWorker).not.toHaveBeenCalled();
    const picture = room.open(2, 1, new ArrayBuffer(16));
    expect(worker.seen.map((m) => m.type)).toEqual(["load", "open"]);
    const shown = room.show(picture, "{}", "stage", { side: 700 });
    const { id } = worker.last();
    expect(worker.last()).toMatchObject({ type: "show", picture, place: "stage", seed: 1, side: 700 });
    const automatic = room.automatic(picture, "");
    worker.say({ type: "text", id: worker.last().id, text: '{"exposure":1}' });
    expect(await automatic).toBe('{"exposure":1}');
    const image = bitmap();
    worker.say({ type: "images", id, images: [image] });
    expect(await shown).toBe(image);
    // Another one was asked for meanwhile.
    const old = room.show(picture, "{}");
    worker.say({ type: "images", id: worker.last().id, images: [] });
    expect(await old).toBeNull();
    const bad = room.file(picture, "", { format: "webp" });
    worker.say({ type: "failed", id: worker.last().id, message: "no such file here" });
    await expect(bad).rejects.toThrow("no such file here");
  });

  it("says why when its worker stops, and closes what comes too late", async () => {
    const { worker, room } = setup();
    const picture = room.open(1, 1, new ArrayBuffer(8));
    const waiting = room.small(picture, ["", "{}"], 50);
    worker.say({ type: "refused", message: "out of memory" });
    await expect(waiting).rejects.toThrow("out of memory");
    expect(worker.terminated).toBe(true);
    await expect(room.show(picture, "")).rejects.toThrow("out of memory");
    const late = bitmap();
    worker.say({ type: "images", id: 999, images: [late] });
    expect(late.close).toHaveBeenCalled();
    room.close();
  });
});

/** The chunks of a PNG by name, and its rows made whole again. */
async function read(file: Blob) {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const view = new DataView(bytes.buffer);
  const chunks: Record<string, Uint8Array> = {};
  for (let at = 8; at < bytes.length; ) {
    const size = view.getUint32(at);
    chunks[String.fromCharCode(...bytes.subarray(at + 4, at + 8))] = bytes.slice(at + 8, at + 8 + size);
    at += size + 12;
  }
  return { chunks, raw: new Uint8Array(inflateSync(chunks.IDAT as Uint8Array)) };
}

describe("picture files", () => {
  it("writes 16 bits with what is transparent and the size in print", async () => {
    const pixels = Uint16Array.of(1, 256, 65535, 65535, 1000, 2, 3, 0, 7, 8, 9, 10, 0, 0, 0, 65535);
    const { chunks, raw } = await read(await pngFile({ width: 2, height: 2, pixels, alpha: true, dpi: 300 }));
    // 16 bits, colour with alpha; 300 dots per inch are 11811 per metre.
    expect([...(chunks.IHDR?.subarray(8, 10) ?? [])]).toEqual([16, 6]);
    expect(new DataView((chunks.pHYs as Uint8Array).buffer).getUint32(0)).toBe(11811);
    const row = 1 + 2 * 8;
    const back: number[] = [];
    const above = new Uint8Array(row);
    for (let y = 0; y < 2; y++) {
      const line = raw.subarray(y * row, (y + 1) * row);
      expect(line[0]).toBe(2);
      for (let i = 1; i < row; i++) above[i] = ((above[i] ?? 0) + (line[i] ?? 0)) & 255;
      for (let i = 1; i < row; i += 2) back.push(((above[i] ?? 0) << 8) | (above[i + 1] ?? 0));
    }
    expect(back).toEqual([...pixels]);
  });

  it("tells finished files their size in print", async () => {
    const pixels = Uint8ClampedArray.of(1, 2, 3, 9);
    const bare = await pngFile({ width: 1, height: 1, pixels });
    const { chunks } = await read(await withDpi(bare, 300));
    expect(Object.keys(chunks)).toEqual(["IHDR", "pHYs", "sRGB", "IDAT", "IEND"]);
    expect(new DataView((chunks.pHYs as Uint8Array).buffer).getUint32(4)).toBe(11811);
    // With a header of its own, and without one.
    const start = [0xff, 0xd8, 0xff, 0xe0, 0, 16, 0x4a, 0x46, 0x49, 0x46, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
    for (const head of [start, [0xff, 0xd8]]) {
      const file = await withDpi(new Blob([Uint8Array.from([...head, 0xff, 0xdb, 7])]), 300);
      expect([...new Uint8Array(await file.arrayBuffer())]).toEqual([
        ...start.slice(0, 13),
        ...[1, 1, 44, 1, 44, 0, 0, 0xff, 0xdb, 7],
      ]);
    }
    const other = new Blob(["RIFF"]);
    expect(await withDpi(other, 300)).toBe(other);
  });

  it("writes 8 bits without the fourth number", async () => {
    const pixels = Uint8ClampedArray.of(1, 2, 3, 9, 4, 5, 6, 9);
    const { chunks, raw } = await read(await pngFile({ width: 1, height: 2, pixels }));
    expect([...(chunks.IHDR?.subarray(8, 10) ?? [])]).toEqual([8, 2]);
    expect(chunks.pHYs).toBeUndefined();
    expect([...raw]).toEqual([2, 1, 2, 3, 2, 3, 3, 3]);
  });

  it("writes the same file from a few rows at a time, and none with rows missing", async () => {
    const [width, height] = [37, 301];
    const pixels = Uint8ClampedArray.from({ length: width * height * 4 }, (_, i) => (i * 7919) >> 5);
    const whole = await read(await pngFile({ width, height, pixels, alpha: true, dpi: 300 }));
    const strips = (rows: number, end = pixels.length) => {
      let at = 0;
      const strip = rows * width * 4;
      return async () => {
        if (at >= end) return null;
        at += strip;
        return pixels.subarray(at - strip, Math.min(end, at));
      };
    };
    for (const rows of [1, 40, 301]) {
      const file = await read(await pngStream({ width, height, alpha: true, dpi: 300 }, strips(rows)));
      expect(file).toEqual(whole);
    }
    await expect(pngStream({ width, height }, strips(40, width * 4 * 300))).rejects.toThrow("missing");
  });

  it("keeps what is put aside in order, also where the browser has no disk for it", async () => {
    const a = await Aside.open();
    for (let i = 0; i < 10; i++) a.append(new Uint8Array(100).fill(i));
    expect(a.size).toBe(1000);
    expect([...(await a.read(395, 10))]).toEqual([3, 3, 3, 3, 3, 4, 4, 4, 4, 4]);
    expect((await a.read(950, 100)).length).toBe(50);
    const b = await Aside.take(a.give());
    expect(a.size).toBe(0);
    b.append(Uint8Array.of(77));
    expect([...(await b.read(998, 9))]).toEqual([9, 9, 77]);
    await b.drop();
    expect(b.size).toBe(0);
  });

  it("puts the size in print into a JPEG, and leaves other files alone", async () => {
    const head = [0xff, 0xd8, 0xff, 0xe0, 0, 16, 0x4a, 0x46, 0x49, 0x46, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 42];
    const made = await withDpi(new Blob([Uint8Array.from(head)], { type: "image/jpeg" }), 150);
    expect([...new Uint8Array(await made.arrayBuffer()).subarray(13, 18)]).toEqual([1, 0, 150, 0, 150]);
    expect(made.size).toBe(head.length);
    const other = new Blob([new Uint8Array(30)]);
    expect(await withDpi(other, 150)).toBe(other);
  });
});
