// A small WebM (Matroska) writer for one video track of images that all last the same.
//
//   EBML | Segment ( SeekHead | Info | Tracks | Cluster... | Cues )
//
// Clusters go straight to the file as they fill. Times are whole milliseconds, as WebM wants them, each
// rounded from the image's exact time, so they never drift.
import { av1Config } from "./decoder.ts";
import { colorOf, type Description, type Muxer, type Packet, type Track } from "./muxer.ts";
import { join, type Sink } from "./sink.ts";

/** Longest cluster, ms. */
const CLUSTER_MS = 5000;
/** A size that is filled in later takes eight bytes. */
const UNKNOWN = Uint8Array.of(1, 255, 255, 255, 255, 255, 255, 255);

function bytesOf(v: number, least = 1): number[] {
  const out: number[] = [];
  let rest = Math.floor(v);
  do {
    out.unshift(rest % 256);
    rest = Math.floor(rest / 256);
  } while (rest > 0 || out.length < least);
  return out;
}

/** A length as EBML writes it, in `width` bytes or as few as it needs. */
export function vint(v: number, width?: number): number[] {
  let n = width ?? 1;
  while (width === undefined && v >= 2 ** (7 * n) - 1) n += 1;
  const out = bytesOf(v, n);
  out[0] = (out[0] ?? 0) | (1 << (8 - n));
  return out;
}

const id = (v: number) => bytesOf(v);
const concat = (parts: readonly (Uint8Array | readonly number[])[]) => {
  const list = parts.map((p) => (p instanceof Uint8Array ? p : Uint8Array.from(p)));
  return join(
    list,
    list.reduce((n, p) => n + p.length, 0),
  );
};
const el = (tag: number, ...parts: (Uint8Array | readonly number[])[]) => {
  const body = concat(parts);
  return concat([id(tag), vint(body.length), body]);
};
const uint = (tag: number, v: number, width = 1) => el(tag, bytesOf(v, width));
const str = (tag: number, s: string) => el(tag, new TextEncoder().encode(s));
const float = (tag: number, v: number) => {
  const b = new Uint8Array(8);
  new DataView(b.buffer).setFloat64(0, v);
  return el(tag, b);
};

const SEGMENT = 0x18538067;
const INFO = 0x1549a966;
const TRACKS = 0x1654ae6b;
const CLUSTER = 0x1f43b675;
const CUES = 0x1c53bb6b;
const DURATION = 0x4489;

export class WebmMuxer implements Muxer {
  readonly mime = "video/webm";
  readonly #sink: Sink;
  readonly #track: Track;
  /** The first byte of the segment's content: positions count from it. */
  #origin = 0;
  #seek: { at: number; info: number; tracks: number } | null = null;
  #durationAt = 0;
  #cluster: { begin: number; blocks: Uint8Array[]; bytes: number } | null = null;
  readonly #cues: { time: number; at: number }[] = [];
  #images = 0;

  constructor(sink: Sink, track: Track) {
    this.#sink = sink;
    this.#track = track;
  }

  #seekHead(info: number, tracks: number, cues: number): Uint8Array {
    // Positions have eight bytes, so that the real ones fit in the place of these.
    const entry = (tag: number, at: number) => el(0x4dbb, el(0x53ab, id(tag)), uint(0x53ac, at, 8));
    return el(0x114d9b74, entry(INFO, info), entry(TRACKS, tracks), entry(CUES, cues));
  }

  async #begin(about: Description | null, first: Uint8Array): Promise<void> {
    const { width, height, fps, codec } = this.#track;
    const head = el(
      0x1a45dfa3,
      uint(0x4286, 1),
      uint(0x42f7, 1),
      uint(0x42f2, 4),
      uint(0x42f3, 8),
      str(0x4282, "webm"),
      uint(0x4287, 4),
      uint(0x4285, 2),
    );
    await this.#sink.write(concat([head, id(SEGMENT), UNKNOWN]));
    this.#origin = this.#sink.length;
    const seek = this.#seekHead(0, 0, 0);
    const duration = float(DURATION, 0);
    const info = el(INFO, uint(0x2ad7b1, 1_000_000), str(0x4d80, "BidCad"), str(0x5741, "BidCad"), duration);
    const c = about?.color ?? colorOf(null);
    const color = el(
      0x55b0,
      uint(0x55b1, c.matrix),
      uint(0x55b9, c.full ? 2 : 1),
      uint(0x55ba, c.transfer),
      uint(0x55bb, c.primaries),
    );
    const av1 = codec.startsWith("av01");
    const tracks = el(
      TRACKS,
      el(
        0xae,
        uint(0xd7, 1),
        uint(0x73c5, 1),
        uint(0x9c, 0),
        uint(0x83, 1),
        str(0x86, av1 ? "V_AV1" : "V_VP9"),
        ...(av1 ? [el(0x63a2, about?.bytes ?? av1Config(codec, first))] : []),
        uint(0x23e383, Math.round(1e9 / fps)),
        el(0xe0, uint(0xb0, width), uint(0xba, height), color),
      ),
    );
    this.#seek = { at: this.#sink.length, info: seek.length, tracks: seek.length + info.length };
    this.#durationAt = this.#sink.length + seek.length + info.length - 8;
    await this.#sink.write(concat([seek, info, tracks]));
  }

  #time(index: number): number {
    return Math.round((index * 1000) / this.#track.fps);
  }

  async #close(): Promise<void> {
    const c = this.#cluster;
    if (!c) return;
    this.#cluster = null;
    await this.#sink.write(concat([id(CLUSTER), vint(c.bytes, 8), ...c.blocks]));
  }

  async add(p: Packet, about: Description | null): Promise<void> {
    if (this.#images === 0) await this.#begin(about, p.data);
    this.#images += 1;
    const time = this.#time(p.index);
    if (this.#cluster && (p.key || time - this.#cluster.begin >= CLUSTER_MS)) await this.#close();
    if (!this.#cluster) {
      if (p.key) this.#cues.push({ time, at: this.#sink.length - this.#origin });
      const begin = uint(0xe7, time);
      this.#cluster = { begin: time, blocks: [begin], bytes: begin.length };
    }
    const c = this.#cluster;
    const off = time - c.begin;
    const head = concat([
      id(0xa3),
      vint(p.data.length + 4),
      [0x81, (off >> 8) & 255, off & 255, p.key ? 0x80 : 0],
    ]);
    c.blocks.push(head, p.data);
    c.bytes += head.length + p.data.length;
  }

  async finish(): Promise<Blob | null> {
    if (this.#images === 0) await this.#begin(null, new Uint8Array(0));
    await this.#close();
    const cues = this.#sink.length - this.#origin;
    const point = (c: { time: number; at: number }) =>
      el(0xbb, uint(0xb3, c.time), el(0xb7, uint(0xf7, 1), uint(0xf1, c.at)));
    await this.#sink.write(el(CUES, ...this.#cues.map(point)));
    const s = this.#seek;
    if (s) await this.#sink.patch(s.at, this.#seekHead(s.info, s.tracks, cues));
    const long = new Uint8Array(8);
    new DataView(long.buffer).setFloat64(0, (this.#images * 1000) / this.#track.fps);
    await this.#sink.patch(this.#durationAt, long);
    await this.#sink.patch(this.#origin - 8, Uint8Array.from(vint(this.#sink.length - this.#origin, 8)));
    return this.#sink.close();
  }
}
