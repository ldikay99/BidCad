// Where a video file goes: a file the person chose, written as it is made, or memory (blobs, which the
// browser may keep on disk) when there is no such file.

export interface Sink {
  /** Bytes written one after the other so far. */
  readonly length: number;
  write(bytes: Uint8Array): Promise<void>;
  /** Write over `bytes.length` bytes at `position`, all of them written before. */
  patch(position: number, bytes: Uint8Array): Promise<void>;
  /** The file is complete. The blob, when it is in memory. */
  close(): Promise<Blob | null>;
  /** Throw everything away. */
  abort(): Promise<void>;
}

/** The part of `FileSystemWritableFileStream` used. */
export interface FileStream {
  write(data: { type: "write"; position: number; data: Uint8Array<ArrayBuffer> }): Promise<void>;
  close(): Promise<void>;
  abort(reason?: unknown): Promise<void>;
}

/** Bytes gathered before they go to a file or a blob. */
const PIECE = 4 << 20;

export class FileSink implements Sink {
  readonly #file: FileStream;
  #length = 0;
  #parts: Uint8Array[] = [];
  #held = 0;

  constructor(file: FileStream) {
    this.#file = file;
  }
  get length(): number {
    return this.#length;
  }
  async write(bytes: Uint8Array): Promise<void> {
    this.#parts.push(bytes);
    this.#held += bytes.length;
    this.#length += bytes.length;
    if (this.#held >= PIECE) await this.#flush();
  }
  async #flush(): Promise<void> {
    if (this.#held === 0) return;
    const data = join(this.#parts, this.#held);
    const position = this.#length - this.#held;
    [this.#parts, this.#held] = [[], 0];
    await this.#file.write({ type: "write", position, data });
  }
  async patch(position: number, bytes: Uint8Array): Promise<void> {
    await this.#flush();
    await this.#file.write({ type: "write", position, data: join([bytes], bytes.length) });
  }
  async close(): Promise<null> {
    await this.#flush();
    await this.#file.close();
    return null;
  }
  async abort(): Promise<void> {
    [this.#parts, this.#held] = [[], 0];
    await this.#file.abort().catch(() => undefined);
  }
}

interface Piece {
  at: number;
  length: number;
  data: Blob | Uint8Array<ArrayBuffer>;
}

export class MemorySink implements Sink {
  readonly #mime: string;
  /** Pieces in order. */
  #pieces: Piece[] = [];
  #parts: Uint8Array[] = [];
  #held = 0;
  #length = 0;

  constructor(mime: string) {
    this.#mime = mime;
  }
  get length(): number {
    return this.#length;
  }
  async write(bytes: Uint8Array): Promise<void> {
    this.#parts.push(bytes);
    this.#held += bytes.length;
    this.#length += bytes.length;
    if (this.#held >= PIECE) this.#flush();
  }
  #flush(): void {
    if (this.#held === 0) return;
    const data = new Blob([join(this.#parts, this.#held)]);
    this.#pieces.push({ at: this.#length - this.#held, length: this.#held, data });
    [this.#parts, this.#held] = [[], 0];
  }
  async patch(position: number, bytes: Uint8Array): Promise<void> {
    this.#flush();
    const end = position + bytes.length;
    const out: Piece[] = [];
    for (const p of this.#pieces) {
      const [from, to] = [Math.max(position, p.at), Math.min(end, p.at + p.length)];
      if (from >= to) {
        out.push(p);
        continue;
      }
      const cut = (a: number, b: number): Piece[] =>
        b > a ? [{ at: p.at + a, length: b - a, data: slice(p.data, a, b) }] : [];
      out.push(...cut(0, from - p.at));
      out.push({
        at: from,
        length: to - from,
        data: join([bytes.subarray(from - position, to - position)], to - from),
      });
      out.push(...cut(to - p.at, p.length));
    }
    this.#pieces = out;
  }
  async close(): Promise<Blob> {
    this.#flush();
    const blob = new Blob(
      this.#pieces.map((p) => p.data),
      { type: this.#mime },
    );
    this.#pieces = [];
    return blob;
  }
  async abort(): Promise<void> {
    [this.#pieces, this.#parts, this.#held] = [[], [], 0];
  }
}

function slice(data: Blob | Uint8Array<ArrayBuffer>, a: number, b: number): Blob | Uint8Array<ArrayBuffer> {
  return data instanceof Blob ? data.slice(a, b) : data.slice(a, b);
}

export function join(parts: readonly Uint8Array[], length: number): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(length);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}
