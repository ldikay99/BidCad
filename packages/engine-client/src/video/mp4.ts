// A small MP4 (ISO base media) writer for one video track of images that all last the same.
//
//   ftyp | mdat (64-bit size, filled in at the end) | moov
//
// Images go straight to the file; only a few numbers for each stay in memory. Times are counted in
// ticks of 1/(fps * TICKS) s, so N images at F a second last N/F seconds exactly.
import { av1Config, vp9Config } from "./decoder.ts";
import { colorOf, type Description, type Muxer, macTime, type Packet, type Track } from "./muxer.ts";
import type { Sink } from "./sink.ts";

/** Ticks of each image. */
const TICKS = 512;
/** Images of one chunk: about a second. */
const MAX_CHUNK_IMAGES = 120;

type Part = number | Uint8Array | readonly Part[];

/** Bytes of numbers (one byte each), arrays and lists of them. */
function flat(parts: readonly Part[], out: number[]): number[] {
  for (const p of parts) {
    if (typeof p === "number") out.push(p & 255);
    else if (p instanceof Uint8Array) for (const b of p) out.push(b);
    else flat(p, out);
  }
  return out;
}
const u16 = (v: number) => [v >>> 8, v];
const u32 = (v: number) => [v >>> 24, v >>> 16, v >>> 8, v];
const u64 = (v: number) => [...u32(Math.floor(v / 2 ** 32)), ...u32(v % 2 ** 32)];
const text = (s: string) => new TextEncoder().encode(s);

function box(name: string, ...parts: Part[]): Uint8Array {
  const body = flat(parts, []);
  return Uint8Array.from([...u32(body.length + 8), ...text(name), ...body]);
}
const full = (name: string, version: number, flags: number, ...parts: Part[]) =>
  box(name, [version, flags >>> 16, flags >>> 8, flags], ...parts);

/** Numbers of four bytes, for tables with a line for each image. */
function table(name: string, head: readonly number[], values: readonly number[]): Uint8Array {
  const out = new Uint8Array(12 + (head.length + values.length) * 4);
  const view = new DataView(out.buffer);
  view.setUint32(0, out.length);
  out.set(text(name), 4);
  let at = 12;
  for (const list of [head, values])
    for (const v of list) {
      view.setUint32(at, v);
      at += 4;
    }
  return out;
}

/** Equal neighbours as [how many, value]. */
function runs(values: readonly number[]): number[] {
  const out: number[] = [];
  for (const v of values) {
    const n = out.length;
    if (n > 0 && out[n - 1] === v) out[n - 2] = (out[n - 2] ?? 0) + 1;
    else out.push(1, v);
  }
  return out;
}

const UNITY = [u32(0x10000), u32(0), u32(0), u32(0), u32(0x10000), u32(0), u32(0), u32(0), u32(0x40000000)];

export class Mp4Muxer implements Muxer {
  readonly mime = "video/mp4";
  readonly #sink: Sink;
  readonly #track: Track;
  #about: Description = { bytes: null, color: colorOf(null) };
  /** The first image, until it is known what is in the others. */
  #first: Uint8Array | null = null;
  readonly #sizes: number[] = [];
  readonly #order: number[] = [];
  readonly #keys: number[] = [];
  /** Where each chunk begins in the file, and how many images it has. */
  readonly #chunks: { at: number; images: number }[] = [];
  #data = 0;

  constructor(sink: Sink, track: Track) {
    this.#sink = sink;
    this.#track = track;
  }

  async #begin(): Promise<void> {
    const kind = this.#track.codec.slice(0, 4);
    const brand = kind === "vp09" ? "" : kind;
    await this.#sink.write(box("ftyp", text("isom"), u32(0x200), text(`isomiso2${brand}mp41`)));
    this.#data = this.#sink.length;
    // Size 1: the real one follows in eight bytes.
    await this.#sink.write(Uint8Array.from([...u32(1), ...text("mdat"), ...u64(16)]));
  }

  async add(p: Packet, about: Description | null): Promise<void> {
    if (this.#sizes.length === 0) await this.#begin();
    if (about && this.#about.bytes === null) this.#about = about;
    if (this.#first === null) this.#first = p.data;
    if (p.key) this.#keys.push(this.#sizes.length + 1);
    const chunk = this.#chunks.at(-1);
    if (!chunk || chunk.images >= Math.min(MAX_CHUNK_IMAGES, Math.max(1, Math.round(this.#track.fps))))
      this.#chunks.push({ at: this.#sink.length, images: 1 });
    else chunk.images += 1;
    this.#sizes.push(p.data.length);
    this.#order.push(p.index);
    await this.#sink.write(p.data);
  }

  async finish(): Promise<Blob | null> {
    if (this.#sizes.length === 0) await this.#begin();
    const size = this.#sink.length - this.#data;
    await this.#sink.write(this.#moov());
    await this.#sink.patch(this.#data + 8, Uint8Array.from(u64(size)));
    return this.#sink.close();
  }

  #moov(): Uint8Array {
    const { width, height, fps } = this.#track;
    const images = this.#sizes.length;
    const scale = Math.round(fps * TICKS);
    const long = images * TICKS;
    const now = macTime(Date.now());
    // The movie's own clock is the track's: no rounding between them.
    const mvhd = full(
      "mvhd",
      0,
      0,
      u32(now),
      u32(now),
      u32(scale),
      u32(long),
      u32(0x10000),
      u16(0x100),
      new Uint8Array(10),
      UNITY,
      new Uint8Array(24),
      u32(2),
    );
    const tkhd = full(
      "tkhd",
      0,
      3,
      u32(now),
      u32(now),
      u32(1),
      u32(0),
      u32(long),
      new Uint8Array(16),
      UNITY,
      u32(width << 16),
      u32(height << 16),
    );
    const mdhd = full("mdhd", 0, 0, u32(now), u32(now), u32(scale), u32(long), u16(0x55c4), u16(0));
    const hdlr = full("hdlr", 0, 0, u32(0), text("vide"), new Uint8Array(12), text("Video"), 0);
    const dinf = box("dinf", full("dref", 0, 0, u32(1), full("url ", 0, 1)));
    const minf = box("minf", full("vmhd", 0, 1, new Uint8Array(8)), dinf, this.#stbl());
    return box("moov", mvhd, box("trak", tkhd, box("mdia", mdhd, hdlr, minf)));
  }

  #stbl(): Uint8Array {
    const { width, height, codec } = this.#track;
    const kind = codec.slice(0, 4);
    const c = this.#about.color;
    const first = this.#first ?? new Uint8Array(0);
    const config =
      kind === "vp09"
        ? full("vpcC", 1, 0, vp9Config(codec, c))
        : kind === "av01"
          ? box("av1C", this.#about.bytes ?? av1Config(codec, first))
          : box("avcC", this.#about.bytes ?? new Uint8Array(0));
    const colr = box(
      "colr",
      text("nclx"),
      u16(c.primaries),
      u16(c.transfer),
      u16(c.matrix),
      c.full ? 0x80 : 0,
    );
    const entry = box(
      kind,
      new Uint8Array(6),
      u16(1),
      new Uint8Array(16),
      u16(width),
      u16(height),
      u32(0x480000),
      u32(0x480000),
      u32(0),
      u16(1),
      new Uint8Array(32),
      u16(24),
      u16(0xffff),
      config,
      colr,
      box("pasp", u32(1), u32(1)),
    );
    const images = this.#sizes.length;
    const offsets = this.#order.map((shown, decoded) => (shown - decoded) * TICKS);
    // Runs of chunks with as many images: [first chunk, images, description].
    const stsc: number[] = [];
    this.#chunks.forEach((c, i) => {
      if (stsc.at(-2) !== c.images) stsc.push(i + 1, c.images, 1);
    });
    const large = this.#chunks.some((c) => c.at > 0xffff_ffff);
    const at = this.#chunks.flatMap((c) => (large ? [Math.floor(c.at / 2 ** 32), c.at % 2 ** 32] : [c.at]));
    const stts = runs(this.#sizes.map(() => TICKS));
    const ctts = runs(offsets);
    // Images shown in another order than they are decoded (offsets may be negative: version 1).
    const reordered = offsets.some((o) => o !== 0);
    const ctsBox = table("ctts", [ctts.length / 2], ctts);
    ctsBox[8] = 1;
    return box(
      "stbl",
      full("stsd", 0, 0, u32(1), entry),
      table("stts", [stts.length / 2], stts),
      reordered ? ctsBox : [],
      table("stss", [this.#keys.length], this.#keys),
      table("stsc", [stsc.length / 3], stsc),
      table("stsz", [0, images], this.#sizes),
      table(large ? "co64" : "stco", [this.#chunks.length], at),
    );
  }
}
