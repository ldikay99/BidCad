// Images in, a video file out: the encoder, the container and the file, one after the other, never holding
// more than a few images.
import type { Encoding } from "./codecs.ts";
import { Mp4Muxer } from "./mp4.ts";
import { colorOf, type Description, type Muxer } from "./muxer.ts";
import type { Sink } from "./sink.ts";
import { WebmMuxer } from "./webm.ts";

/** Images waiting for the encoder at most, and bytes waiting for the file. */
export const MAX_WAITING = 4;
const MAX_UNWRITTEN = 32 << 20;
/** Seconds between images that stand alone: players jump to these. */
const KEY_EVERY = 2;

export class EncoderFailed extends Error {
  override readonly name = "EncoderFailed";
}
export class FileFailed extends Error {
  override readonly name = "FileFailed";
}

export class VideoFile {
  readonly #encoder: VideoEncoder;
  readonly #muxer: Muxer;
  readonly #sink: Sink;
  readonly #fps: number;
  readonly #keys: number;
  #error: Error | null = null;
  #writing: Promise<void> = Promise.resolve();
  #unwritten = 0;
  #wake: (() => void) | null = null;
  /** Images in the file. */
  done = 0;
  onDone: () => void = () => undefined;

  constructor(encoding: Encoding, track: { width: number; height: number; fps: number }, sink: Sink) {
    this.#fps = track.fps;
    this.#keys = Math.max(1, Math.round(track.fps * KEY_EVERY));
    this.#sink = sink;
    const full = { ...track, codec: encoding.config.codec };
    this.#muxer = encoding.container === "mp4" ? new Mp4Muxer(sink, full) : new WebmMuxer(sink, full);
    this.#encoder = new VideoEncoder({
      output: (chunk, meta) => this.#take(chunk, meta),
      error: (e) => this.#fail(new EncoderFailed(e.message)),
    });
    this.#encoder.addEventListener("dequeue", () => this.#stir());
    this.#encoder.configure(encoding.config);
  }

  get bytes(): number {
    return this.#sink.length;
  }
  get waiting(): number {
    return this.#encoder.state === "configured" ? this.#encoder.encodeQueueSize : 0;
  }

  #fail(e: Error): void {
    this.#error ??= e;
    this.#stir();
  }
  #stir(): void {
    this.#wake?.();
    this.#wake = null;
  }

  #take(chunk: EncodedVideoChunk, meta?: EncodedVideoChunkMetadata): void {
    const data = new Uint8Array(chunk.byteLength);
    chunk.copyTo(data);
    const c = meta?.decoderConfig;
    const about: Description | null = c
      ? { bytes: c.description === undefined ? null : bytesOf(c.description), color: colorOf(c.colorSpace) }
      : null;
    const packet = {
      data,
      index: Math.round((chunk.timestamp * this.#fps) / 1e6),
      key: chunk.type === "key",
    };
    this.#unwritten += data.length;
    this.#writing = this.#writing.then(async () => {
      if (this.#error) return;
      try {
        await this.#muxer.add(packet, about);
      } catch (e) {
        this.#fail(new FileFailed(e instanceof Error ? e.message : String(e)));
        return;
      }
      this.#unwritten -= data.length;
      this.done += 1;
      this.onDone();
      this.#stir();
    });
  }

  /** Take image `index`, when there is room for it; it is closed here. */
  async add(index: number, image: VideoFrame | ImageBitmap | OffscreenCanvas): Promise<void> {
    const timestamp = Math.round((index * 1e6) / this.#fps);
    const duration = Math.round(((index + 1) * 1e6) / this.#fps) - timestamp;
    // A canvas is read before anything else happens to it.
    const frame = new VideoFrame(image, { timestamp, duration, alpha: "discard" });
    if ("close" in image) image.close();
    try {
      while (!this.#error && (this.waiting >= MAX_WAITING || this.#unwritten > MAX_UNWRITTEN))
        await new Promise<void>((resolve) => {
          this.#wake = resolve;
        });
      if (this.#error) throw this.#error;
      this.#encoder.encode(frame, { keyFrame: index % this.#keys === 0 });
    } finally {
      frame.close();
    }
  }

  async finish(): Promise<Blob | null> {
    try {
      await this.#encoder.flush();
    } catch (e) {
      this.#fail(new EncoderFailed(e instanceof Error ? e.message : String(e)));
    }
    await this.#writing;
    if (this.#error) throw this.#error;
    this.#encoder.close();
    try {
      return await this.#muxer.finish();
    } catch (e) {
      throw new FileFailed(e instanceof Error ? e.message : String(e));
    }
  }

  async abort(): Promise<void> {
    this.#fail(new EncoderFailed("The video was cancelled."));
    if (this.#encoder.state !== "closed") this.#encoder.close();
    await this.#writing;
    await this.#sink.abort();
  }
}

function bytesOf(d: AllowSharedBufferSource): Uint8Array {
  return ArrayBuffer.isView(d)
    ? new Uint8Array(d.buffer, d.byteOffset, d.byteLength).slice()
    : new Uint8Array(d).slice();
}
