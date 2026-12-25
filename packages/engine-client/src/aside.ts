// Bytes that are too many for the memory of the page, put aside by a worker: on the computer's own disk, in the
// place that browsers keep for a site, and in blobs where there is none or it is full. Written from the first
// byte to the last, read from anywhere, gone when they are dropped.

/** What a worker has put aside, to be sent to another one, which then answers for it. */
export interface AsideFile {
  /** The file on the disk that begins it; `null`: there is none. */
  name: string | null;
  /** How long that is, and what comes after it. */
  onDisk: number;
  rest: Blob;
}

/** `FileSystemSyncAccessHandle`: only workers have it. */
interface Handle {
  read(into: Uint8Array, at: { at: number }): number;
  write(bytes: Uint8Array, at: { at: number }): number;
  truncate(size: number): void;
  close(): void;
}
type SyncFile = FileSystemFileHandle & { createSyncAccessHandle(): Promise<Handle> };

const PREFIX = "bidcad-aside-";
/** What a page that crashed left there is thrown away when it is this old, ms. (What is in use cannot be.) */
const LEFT_MS = 10 * 60_000;

const folder = () => navigator.storage.getDirectory();

async function sweep(dir: FileSystemDirectoryHandle): Promise<void> {
  const files = (dir as unknown as { values(): AsyncIterable<FileSystemHandle> }).values();
  for await (const f of files) {
    if (f.kind !== "file" || !f.name.startsWith(PREFIX)) continue;
    try {
      const { lastModified } = await (f as FileSystemFileHandle).getFile();
      if (Date.now() - lastModified > LEFT_MS) await dir.removeEntry(f.name);
    } catch {
      // Another tab has it.
    }
  }
}

/** Throw away what is left there of pages that are gone. */
export async function sweepAside(): Promise<void> {
  try {
    await sweep(await folder());
  } catch {
    // This browser keeps nothing.
  }
}

export class Aside {
  #name: string | null;
  #file: Handle | null;
  #onDisk = 0;
  #rest: Blob[] = [];

  private constructor(name: string | null, file: Handle | null) {
    this.#name = name;
    this.#file = file;
  }

  static async open(): Promise<Aside> {
    const name = PREFIX + crypto.randomUUID();
    try {
      const dir = await folder();
      await sweep(dir);
      const file = (await dir.getFileHandle(name, { create: true })) as SyncFile;
      return new Aside(name, await file.createSyncAccessHandle());
    } catch {
      // A private window, or a browser without.
      return new Aside(null, null);
    }
  }

  /** Take over what another worker put aside. */
  static async take(f: AsideFile): Promise<Aside> {
    let file: Handle | null = null;
    if (f.name !== null) {
      const dir = await folder();
      file = await ((await dir.getFileHandle(f.name)) as SyncFile).createSyncAccessHandle();
    }
    const out = new Aside(f.name, file);
    out.#onDisk = f.onDisk;
    out.#rest = [f.rest];
    return out;
  }

  get size(): number {
    return this.#rest.reduce((n, b) => n + b.size, this.#onDisk);
  }

  append(bytes: Uint8Array<ArrayBuffer>): void {
    if (this.#file !== null && this.#rest.length === 0) {
      try {
        let done = 0;
        while (done < bytes.length) {
          const n = this.#file.write(bytes.subarray(done), { at: this.#onDisk + done });
          if (n <= 0) throw new Error("the disk is full");
          done += n;
        }
        // (A private window keeps about a gigabyte in a file, and says it wrote the rest too.)
        const end = this.#onDisk + bytes.length;
        const last = new Uint8Array(1);
        if (
          end > 0 &&
          (this.#file.read(last, { at: end - 1 }) !== 1 || last[0] !== (bytes.at(-1) ?? last[0]))
        )
          throw new Error("not all of it was written");
        this.#onDisk = end;
        return;
      } catch {
        // The disk is full: the browser finds a place for the rest.
        this.#file.truncate(this.#onDisk);
      }
    }
    this.#rest.push(new Blob([bytes]));
  }

  /** The bytes from place `at` on, as many as there are of `length`. */
  async read(at: number, length: number): Promise<Uint8Array<ArrayBuffer>> {
    const out = new Uint8Array(Math.max(0, Math.min(length, this.size - at)));
    let done = 0;
    const here = Math.min(out.length, this.#onDisk - at);
    while (this.#file !== null && done < here) {
      const n = this.#file.read(out.subarray(done, here), { at: at + done });
      if (n <= 0) throw new Error("What was put aside could not be read.");
      done += n;
    }
    let from = this.#onDisk;
    for (const b of this.#rest) {
      const start = at + done - from;
      if (done < out.length && start < b.size) {
        const part = b.slice(Math.max(0, start), start + out.length - done);
        out.set(new Uint8Array(await part.arrayBuffer()), done);
        done += part.size;
      }
      from += b.size;
    }
    return out;
  }

  /** Give it to another worker (`take`): it is not this one's any more. */
  give(): AsideFile {
    this.#file?.close();
    const out = { name: this.#name, onDisk: this.#onDisk, rest: new Blob(this.#rest) };
    [this.#name, this.#file, this.#onDisk, this.#rest] = [null, null, 0, []];
    return out;
  }

  async drop(): Promise<void> {
    const { name } = this.give();
    if (name !== null) await (await folder()).removeEntry(name).catch(() => undefined);
  }
}
