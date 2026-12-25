// The page's door to the darkroom: it keeps the light of finished pictures and makes them again with another
// grade (`render.grade`), small previews of them, and files, without tracing anything again.
import type { AsideFile } from "../aside.ts";
import type { DarkroomReply, DarkroomRequest, FileOptions } from "./messages.ts";

export interface DarkroomOptions {
  /** Whether the graphics card may be used (default true). */
  card?: boolean;
  /** The worker module and the wasm (default: this package's). */
  workerUrl?: string | URL;
  wasmUrl?: string | URL;
  /** How the worker is made (tests). */
  createWorker?: () => Worker;
}

interface Waiting {
  resolve: (m: DarkroomReply) => void;
  reject: (e: Error) => void;
}
// (Of every member of a union.)
type Asked<T> = T extends { id: number } ? Omit<T, "id"> : never;

export class Darkroom {
  readonly #options: DarkroomOptions;
  readonly #waiting = new Map<number, Waiting>();
  #worker: Worker | null = null;
  #dead: Error | null = null;
  #next = 1;
  #card = "";

  constructor(options: DarkroomOptions = {}) {
    this.#options = options;
  }

  /** The card that makes the pictures; empty: the processor does, or it is not known yet. */
  get card(): string {
    return this.#card;
  }

  /** Keep the light of a picture (`Render3dResult.light`; it is gone from the page then). */
  open(width: number, height: number, light: ArrayBuffer | AsideFile): number {
    const picture = this.#next++;
    const move = light instanceof ArrayBuffer ? [light] : [];
    this.#send({ type: "open", picture, width, height, light }, move);
    return picture;
  }

  /** Keep it on the disk instead of in memory. Everything can still be done with it, a little slower. */
  putAside(picture: number): void {
    if (this.#worker !== null) this.#send({ type: "aside", picture });
  }

  /** Forget it. */
  forget(picture: number): void {
    if (this.#worker !== null) this.#send({ type: "close", picture });
  }

  /**
   * The picture with a grade; `null` when another one was asked for in the same `place` before this one was
   * begun. The caller closes it. `side`: the longest side that is seen of it; without a card it is made no
   * larger than about that (0: always whole).
   */
  async show(
    picture: number,
    grade: string,
    place = "",
    { seed = 1, side = 0 }: { seed?: number; side?: number } = {},
  ): Promise<ImageBitmap | null> {
    const m = await this.#ask({ type: "show", picture, grade, seed, place, side });
    return m.type === "images" ? (m.images[0] ?? null) : null;
  }

  /** The picture at most `side` pixels large, with each of these grades. The caller closes them. */
  async small(picture: number, grades: string[], side: number): Promise<ImageBitmap[]> {
    const m = await this.#ask({ type: "small", picture, grades, side });
    return m.type === "images" ? m.images : [];
  }

  /** A grade with the exposure and the white that suit the picture. */
  async automatic(picture: number, grade: string): Promise<string> {
    const m = await this.#ask({ type: "automatic", picture, grade });
    return m.type === "text" ? m.text : grade;
  }

  /** The picture as a file. */
  async file(picture: number, grade: string, options: FileOptions, seed = 1): Promise<Blob> {
    const m = await this.#ask({ type: "file", picture, grade, seed, options });
    if (m.type !== "file") throw new Error("The darkroom gave no file.");
    return m.blob;
  }

  close(): void {
    this.#end(new Error("The darkroom was closed."));
  }

  #ask(m: Asked<DarkroomRequest>): Promise<DarkroomReply> {
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
      this.#send({ ...m, id } as DarkroomRequest);
      if (this.#dead) this.#end(this.#dead);
    });
  }

  #send(m: DarkroomRequest, transfer: Transferable[] = []): void {
    if (this.#dead) return;
    this.#worker ??= this.#start();
    this.#worker.postMessage(m, transfer);
  }

  #start(): Worker {
    const { card = true, createWorker, wasmUrl, workerUrl } = this.#options;
    // The literal form, so bundlers emit the worker (see `client.ts`).
    const worker =
      createWorker?.() ??
      (workerUrl === undefined
        ? new Worker(new URL("./darkroomWorker.ts", import.meta.url), {
            type: "module",
            name: "bidcad-darkroom",
          })
        : new Worker(workerUrl, { type: "module", name: "bidcad-darkroom" }));
    worker.onmessage = (e: MessageEvent<DarkroomReply>) => this.#told(e.data);
    worker.onerror = (e) => {
      e.preventDefault();
      this.#end(new Error(e.message || "The worker of the darkroom could not be loaded."));
    };
    worker.postMessage({ type: "load", card, ...(wasmUrl ? { wasmUrl: String(wasmUrl) } : {}) });
    return worker;
  }

  #told(m: DarkroomReply): void {
    if (m.type === "loaded") this.#card = m.card;
    else if (m.type === "refused") this.#end(new Error(m.message));
    else {
      const w = this.#waiting.get(m.id);
      this.#waiting.delete(m.id);
      if (m.type === "failed") w?.reject(new Error(m.message));
      else if (w) w.resolve(m);
      else if (m.type === "images") for (const i of m.images) i.close();
    }
  }

  #end(why: Error): void {
    this.#dead ??= why;
    this.#worker?.terminate();
    this.#worker = null;
    for (const w of this.#waiting.values()) w.reject(why);
    this.#waiting.clear();
  }
}
