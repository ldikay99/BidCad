// The parts of a video that need no browser: containers, sinks, codecs and cameras.
import { describe, expect, it } from "vitest";
import { bitrate, candidates, chooseEncoding, evenSize } from "../src/video/codecs.ts";
import { FILM_NUMBERS } from "../src/video/messages.ts";
import { Mp4Muxer } from "../src/video/mp4.ts";
import { colorOf, type Muxer } from "../src/video/muxer.ts";
import { RUN } from "../src/video/pace.ts";
import { lightAt } from "../src/video/shutter.ts";
import { FileSink, MemorySink, type Sink } from "../src/video/sink.ts";
import { stepOptions, VIDEO_STEPS } from "../src/video/steps.ts";
import { fewOf, poseAt, untilAt } from "../src/video/video.ts";
import { vint, WebmMuxer } from "../src/video/webm.ts";

const about = { bytes: Uint8Array.of(1, 100, 0, 40, 255, 225, 0, 0), color: colorOf(null) };

/** Images whose bytes tell which one they are. */
const packet = (i: number, key = i % 30 === 0) => ({
  data: new Uint8Array(100 + (i % 7)).fill(i & 255),
  index: i,
  key,
});

async function film(m: Muxer, images: number, order: (i: number) => number = (i) => i): Promise<Uint8Array> {
  for (let i = 0; i < images; i++)
    await m.add({ ...packet(order(i)), key: i % 30 === 0 }, i === 0 ? about : null);
  const blob = await m.finish();
  if (!blob) throw new Error("no blob");
  return new Uint8Array(await blob.arrayBuffer());
}

interface Box {
  name: string;
  at: number;
  body: Uint8Array;
}
function boxes(b: Uint8Array): Box[] {
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const out: Box[] = [];
  let at = 0;
  while (at < b.length) {
    let size = v.getUint32(at);
    const name = String.fromCharCode(...b.subarray(at + 4, at + 8));
    let head = 8;
    if (size === 1) {
      size = Number(v.getBigUint64(at + 8));
      head = 16;
    }
    expect(size).toBeGreaterThanOrEqual(head);
    out.push({ name, at, body: b.subarray(at + head, at + size) });
    at += size;
  }
  expect(at).toBe(b.length);
  return out;
}
const inside = (b: Uint8Array, ...path: string[]): Uint8Array =>
  path.reduce((body, name) => {
    const found = boxes(body).find((x) => x.name === name);
    if (!found) throw new Error(`no ${name}`);
    return found.body;
  }, b);
const words = (b: Uint8Array) => {
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  return Array.from({ length: Math.floor(b.length / 4) }, (_, i) => v.getUint32(i * 4));
};

describe("mp4", () => {
  const track = { width: 1920, height: 1080, fps: 30, codec: "avc1.640028" };

  it("holds every image where its tables say, with exact times", async () => {
    const file = await film(new Mp4Muxer(new MemorySink("video/mp4"), track), 95);
    expect(boxes(file).map((x) => x.name)).toEqual(["ftyp", "mdat", "moov"]);
    const media = inside(file, "moov", "trak", "mdia");
    const [, , , scale, long] = words(inside(media, "mdhd"));
    expect((long ?? 0) / (scale ?? 1)).toBe(95 / 30);
    const table = inside(media, "minf", "stbl");
    expect(words(inside(table, "stts")).slice(1)).toEqual([1, 95, 512]);
    expect(words(inside(table, "stss")).slice(1)).toEqual([4, 1, 31, 61, 91]);
    expect(boxes(table).some((x) => x.name === "ctts")).toBe(false);
    const sizes = words(inside(table, "stsz")).slice(3);
    const chunks = words(inside(table, "stco")).slice(2);
    const runs = words(inside(table, "stsc")).slice(2);
    // Walk the chunks as a player does.
    let image = 0;
    chunks.forEach((offset, c) => {
      let count = 0;
      for (let r = 0; r < runs.length; r += 3) if ((runs[r] ?? 0) <= c + 1) count = runs[r + 1] ?? 0;
      let at = offset;
      for (let k = 0; k < count; k++) {
        expect(file[at]).toBe(image & 255);
        expect(sizes[image]).toBe(100 + (image % 7));
        at += sizes[image] ?? 0;
        image += 1;
      }
    });
    expect(image).toBe(95);
  });

  it("tells decoders of the other codecs what they need", async () => {
    const entry = async (codec: string, bytes: number[]) => {
      const muxer = new Mp4Muxer(new MemorySink("video/mp4"), { ...track, codec });
      await muxer.add({ data: Uint8Array.from(bytes), index: 0, key: true }, null);
      const file = new Uint8Array(await ((await muxer.finish()) as Blob).arrayBuffer());
      const stsd = inside(file, "moov", "trak", "mdia", "minf", "stbl", "stsd").subarray(8);
      const [own] = boxes(stsd);
      return { name: own?.name, file, stsd };
    };
    const has = (b: Uint8Array, name: string, body: number[]) =>
      Buffer.from(b).includes(Buffer.from([0, 0, 0, body.length + 8, ...Buffer.from(name), ...body]));
    const vp9 = await entry("vp09.00.41.08", [1, 2, 3]);
    expect(vp9.name).toBe("vp09");
    // Version 1; profile, level 4.1, 8 bits with colour for two by two pixels, BT.709.
    expect(has(vp9.stsd, "vpcC", [1, 0, 0, 0, 0, 41, 0x82, 1, 1, 1, 0, 0])).toBe(true);
    // A mark between images, then the head of the sequence: profile 0, no times, one layer, level 4.1 (9), main.
    const head = [0x0a, 0x04, 0x00, 0x00, 0x00, 0x4a];
    const av1 = await entry("av01.0.08M.08", [0x12, 0x00, ...head, 0x32, 0x01, 0xff]);
    expect(av1.name).toBe("av01");
    expect(has(av1.stsd, "av1C", [0x81, 9, 0x0c, 0, ...head])).toBe(true);
  });

  it("says when images are shown in another order than they are decoded", async () => {
    const file = await film(new Mp4Muxer(new MemorySink("video/mp4"), track), 4, (i) => [0, 2, 1, 3][i] ?? i);
    const ctts = inside(file, "moov", "trak", "mdia", "minf", "stbl", "ctts");
    expect(ctts[0]).toBe(1);
    expect(
      words(ctts)
        .slice(1)
        .map((v) => v | 0),
    ).toEqual([4, 1, 0, 1, 512, 1, -512, 1, 0]);
  });
});

/** Elements of a WebM file, those with others in them opened. */
function elements(b: Uint8Array, from = 0, to = b.length): { id: number; at: number; body: Uint8Array }[] {
  const out: { id: number; at: number; body: Uint8Array }[] = [];
  let at = from;
  while (at < to) {
    const begin = at;
    const n = Math.clz32(b[at] ?? 0) - 23;
    let id = 0;
    for (let i = 0; i < n; i++) id = id * 256 + (b[at++] ?? 0);
    const w = Math.clz32(b[at] ?? 0) - 23;
    let size = (b[at++] ?? 0) & ((1 << (8 - w)) - 1);
    for (let i = 1; i < w; i++) size = size * 256 + (b[at++] ?? 0);
    out.push({ id, at: begin, body: b.subarray(at, at + size) });
    at += size;
  }
  expect(at).toBe(to);
  return out;
}
const whole = (b: Uint8Array) => b.reduce((v, x) => v * 256 + x, 0);

describe("webm", () => {
  it("writes lengths as short as they fit", () => {
    expect(vint(0)).toEqual([0x80]);
    expect(vint(126)).toEqual([0xfe]);
    // All ones means "unknown".
    expect(vint(127)).toEqual([0x40, 0x7f]);
    expect(vint(5, 8)).toEqual([1, 0, 0, 0, 0, 0, 0, 5]);
  });

  it("holds every image at its time, and where to jump to", async () => {
    const track = { width: 640, height: 360, fps: 24, codec: "vp09.00.30.08" };
    const file = await film(new WebmMuxer(new MemorySink("video/webm"), track), 100);
    const [head, segment] = elements(file);
    expect(head?.id).toBe(0x1a45dfa3);
    expect(segment?.id).toBe(0x18538067);
    const parts = elements(segment?.body ?? new Uint8Array());
    expect(parts.map((p) => p.id)).toEqual([
      0x114d9b74, 0x1549a966, 0x1654ae6b, 0x1f43b675, 0x1f43b675, 0x1f43b675, 0x1f43b675, 0x1c53bb6b,
    ]);
    const info = elements(parts[1]?.body ?? new Uint8Array()).find((e) => e.id === 0x4489);
    const d = info?.body ?? new Uint8Array(8);
    expect(new DataView(d.buffer, d.byteOffset, 8).getFloat64(0)).toBeCloseTo(100_000 / 24, 6);
    // The table at the head says where each part begins.
    for (const seek of elements(parts[0]?.body ?? new Uint8Array())) {
      const [id, at] = elements(seek.body);
      expect(parts.find((p) => p.at === whole(at?.body ?? new Uint8Array()))?.id).toBe(
        whole(id?.body ?? new Uint8Array()),
      );
    }
    let image = 0;
    for (const c of parts.filter((p) => p.id === 0x1f43b675)) {
      const [time, ...blocks] = elements(c.body);
      const begin = whole(time?.body ?? new Uint8Array());
      for (const b of blocks) {
        const off = ((b.body[1] ?? 0) << 8) | (b.body[2] ?? 0);
        expect(begin + off).toBe(Math.round((image * 1000) / 24));
        expect(b.body[4]).toBe(image & 255);
        image += 1;
      }
    }
    expect(image).toBe(100);
  });
});

describe("sinks", () => {
  const written = async (sink: Sink) => {
    for (let i = 0; i < 40; i++) await sink.write(new Uint8Array(300_000).fill(i));
    await sink.patch(4_194_300, Uint8Array.of(201, 202, 203, 204, 205, 206, 207, 208, 209, 210));
    return sink.close();
  };
  const expected = () => {
    const all = new Uint8Array(12_000_000);
    for (let i = 0; i < 40; i++) all.fill(i, i * 300_000, (i + 1) * 300_000);
    for (let i = 0; i < 10; i++) all[4_194_300 + i] = 201 + i;
    return all;
  };

  it("give the same bytes in memory and in a file", async () => {
    const blob = await written(new MemorySink("video/mp4"));
    expect(blob?.type).toBe("video/mp4");
    expect(Buffer.compare(Buffer.from((await blob?.arrayBuffer()) ?? new ArrayBuffer(0)), expected())).toBe(
      0,
    );
    const disk = new Uint8Array(12_000_000);
    let largest = 0;
    const stream = {
      write: async (w: { position: number; data: Uint8Array }) => {
        largest = Math.max(largest, w.data.length);
        disk.set(w.data, w.position);
      },
      close: async () => undefined,
      abort: async () => undefined,
    };
    expect(await written(new FileSink(stream))).toBeNull();
    expect(Buffer.compare(disk, expected())).toBe(0);
    // Pieces, never the whole of it.
    expect(largest).toBeLessThan(5 << 20);
  });
});

describe("codecs", () => {
  const full = { width: 1920, height: 1080, fps: 30, quality: "good" } as const;

  it("asks for a level that holds the size and the speed", () => {
    const names = (w: number, h: number, fps: number, container: "mp4" | "webm" = "mp4") =>
      candidates({ width: w, height: h, fps, quality: "good" }, container);
    expect(names(1920, 1080, 30)).toEqual([
      "avc1.640028",
      "avc1.4d0028",
      "avc1.42e028",
      "vp09.00.40.08",
      "av01.0.08M.08",
    ]);
    expect(names(1920, 1080, 30, "webm")).toEqual(["vp09.00.40.08", "av01.0.08M.08"]);
    expect(names(1920, 1080, 60)[0]).toBe("avc1.64002a");
    expect(names(3840, 2160, 60)[0]).toBe("avc1.640034");
    expect(names(1080, 1920, 24)[0]).toBe("avc1.640028");
    expect(names(20_000, 20_000, 30)).toEqual([]);
  });

  it("makes the kind of file that was chosen, or none", async () => {
    const asked: string[] = [];
    const browser = (yes: (c: VideoEncoderConfig) => boolean) => ({
      isConfigSupported: async (c: VideoEncoderConfig) => {
        asked.push(`${c.codec} ${c.hardwareAcceleration}`);
        return { supported: yes(c) };
      },
    });
    const works = async () => true;
    const all = await chooseEncoding(
      full,
      undefined,
      browser(() => true),
      works,
    );
    expect(all).toMatchObject({
      container: "mp4",
      hardware: true,
      config: { codec: "avc1.640028", avc: { format: "avc" } },
    });
    const soft = await chooseEncoding(
      full,
      undefined,
      browser((c) => c.hardwareAcceleration !== "prefer-hardware"),
      works,
    );
    expect(soft).toMatchObject({ container: "mp4", hardware: false });
    const free = await chooseEncoding(
      full,
      undefined,
      browser((c) => !c.codec.startsWith("avc1")),
      works,
    );
    // Without H.264 it is still an MP4.
    expect(free).toMatchObject({ container: "mp4", config: { codec: "vp09.00.40.08" } });
    expect(free?.config).not.toHaveProperty("avc");
    // H.264 without the card comes before the others with it: more programs open it.
    const mixed = await chooseEncoding(
      full,
      "mp4",
      browser((c) => c.codec.startsWith("avc1") === (c.hardwareAcceleration !== "prefer-hardware")),
      works,
    );
    expect(mixed).toMatchObject({ hardware: false, config: { codec: "avc1.640028" } });
    // Only a browser that makes the other kind: it is not taken instead.
    const other = browser((c) => c.codec.startsWith("avc1"));
    expect(await chooseEncoding(full, "webm", other, works)).toBeNull();
    expect(
      await chooseEncoding(
        full,
        undefined,
        browser(() => false),
        works,
      ),
    ).toBeNull();
    // It says yes and does not start: the next one.
    const lies = await chooseEncoding(
      full,
      undefined,
      browser(() => true),
      async (c) => c.hardwareAcceleration !== "prefer-hardware",
    );
    expect(lies).toMatchObject({ container: "mp4", hardware: false });
    expect(
      await chooseEncoding(
        full,
        "webm",
        browser(() => true),
        works,
      ),
    ).toMatchObject({ container: "webm" });
  });

  it("gives more bits to more pixels and more images, not in proportion to the images", () => {
    expect(bitrate({ ...full, quality: "best" })).toBeGreaterThan(bitrate(full));
    expect(bitrate({ ...full, fps: 60 })).toBeLessThan(2 * bitrate(full));
    expect(evenSize({ width: 1081, height: 1920 })).toEqual({ width: 1080, height: 1920 });
  });
});

describe("cameras of images", () => {
  it("look where the engine says, also straight down", () => {
    const poses = Float64Array.of(
      ...[1, 2, 3, Math.PI / 2, 0, 4, 1, 0, 4, 0, 0, 0.9, 2, 1, 0],
      ...[0, 0, 10, 0, Math.PI / 2, 5, 0.8, 0, 5, 0, 2, 0.9, 2, 0, 1],
      ...[0, 0, 2, 0, 0, 5, 0.8, Math.PI / 2, 5, 0, 0, 0.9, 2, 1, 0],
    );
    const a = poseAt(poses, 0);
    expect(a.target[0]).toBeCloseTo(5);
    expect(a.target[1]).toBeCloseTo(2);
    expect(a.target[2]).toBeCloseTo(3);
    const b = poseAt(poses, 1);
    expect(b.target[2]).toBeCloseTo(5);
    expect(b.up?.[1]).toBeCloseTo(1);
    expect(b.fov).toBe(0.8);
    // Two stops brighter than the scene is.
    expect([b.exposure, poseAt(poses, 1, 0).exposure]).toEqual([1, 4]);
    // Leaning to the right by a quarter turn, up is to the right.
    const c = poseAt(poses, 2);
    expect(c.up?.[0]).toBeCloseTo(1);
    expect(c.up?.[2]).toBeCloseTo(0);
    expect([0, 1, 2].map((i) => lightAt(poses, i).cut)).toEqual([true, false, true]);
    expect([0, 1, 2].map((i) => lightAt(poses, i).opens)).toEqual([false, true, false]);
  });

  it("tell the lens, and all is sharp without an f-number", () => {
    const fov = 2 * Math.atan(18 / 50);
    const of = (focus: number, blur: number) =>
      poseAt(Float64Array.of(0, 0, 0, 0, 0, 4, fov, 0, focus, blur, 0, 0.9, 2, 1), 0);
    // A lens of 50 mm at f/2 is open 25 mm wide.
    expect(of(3, 2).opening).toBeCloseTo(0.0125);
    expect(of(3, 2).focus).toBe(3);
    expect(of(3, 0).opening).toBe(0);
  });

  it("go on for half of the time the shutter is open, and never towards the next shot", () => {
    const image = (x: number, azimuth: number, cut = 0) => [
      x,
      0,
      0,
      azimuth,
      0,
      4,
      1,
      0,
      4,
      0,
      0,
      0.9,
      2,
      cut,
      0,
    ];
    const poses = Float64Array.of(
      ...[...image(0, 3.1, 1), ...image(1, -3.1), ...image(3, -3.1)],
      ...[...image(50, 0, 1), ...image(50, 0)],
      ...image(90, 0, 1),
    );
    const eye = (i: number, share: number) => untilAt(poses, i, share)?.eye[0];
    expect(eye(0, 0.5)).toBeCloseTo(0.25);
    expect(eye(1, 1)).toBeCloseTo(2);
    // Where a shot ends, as it came.
    expect(eye(2, 0.5)).toBeCloseTo(3.5);
    // It turns the shorter way.
    const turned = untilAt(poses, 0, 1);
    const along = (k: number) => (turned?.target[k] ?? 0) - (turned?.eye[k] ?? 0);
    const side = Math.atan2(along(0), along(1));
    expect(Math.abs(side)).toBeCloseTo(Math.PI, 1);
    // Still, alone in its shot, or not wanted: nothing.
    expect([untilAt(poses, 3, 0.5), untilAt(poses, 5, 0.5), untilAt(poses, 0, 0)]).toEqual([
      null,
      null,
      null,
    ]);
  });
});

describe("what a video takes", () => {
  const film = (images: number) => {
    const poses = new Float64Array(images * FILM_NUMBERS);
    for (let i = 0; i < images; i++) poses[i * FILM_NUMBERS] = i;
    return poses;
  };
  const taken = (few: Float64Array) =>
    Array.from({ length: few.length / FILM_NUMBERS }, (_, i) => [
      few[i * FILM_NUMBERS],
      Number(lightAt(few, i).cut),
    ]);

  it("is told by short runs of images, the first where it begins, each a shot of its own", () => {
    const few = taken(fewOf(film(300), 300));
    expect(few).toHaveLength(4 * RUN);
    const begins = few.filter(([, cut]) => cut === 1);
    expect(begins.map(([x]) => x)).toEqual([0, 75, 150, 225]);
    expect(few.slice(RUN, RUN + 3).map(([x]) => x)).toEqual([75, 76, 77]);
  });

  it("is told by all the images there are when they are few", () => {
    for (const n of [1, 2, 3, 4, 5, 9]) {
      const seen = taken(fewOf(film(n), n)).map(([x]) => x ?? -1);
      expect(seen.length).toBeGreaterThan(0);
      expect(seen.every((x) => x >= 0 && x < n)).toBe(true);
    }
  });

  it("grows with each step: every one leaves out less than the one before", () => {
    const left = VIDEO_STEPS.map((s) => Object.values(stepOptions(s).parts ?? {}).filter((v) => v === false));
    expect(left.map((l) => l.length)).toEqual([6, 2, 0, 0]);
    expect(VIDEO_STEPS.map((s) => stepOptions(s).motionBlur > 0)).toEqual([false, false, true, true]);
  });
});
