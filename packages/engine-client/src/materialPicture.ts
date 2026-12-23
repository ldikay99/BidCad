// Small pictures of materials for panels, made by one worker with the path tracer's module: it comes with the
// first picture and leaves when none was asked for in a while.
import type { RenderWorkerMessage, RenderWorkerRequest } from "./render3d.ts";
import { loading, newWorker, type WorkerOptions } from "./renderSpeed.ts";

export interface MaterialPictureRequest {
  /** As `model3d.materials` lists it; what is not known there is left out of account. */
  material: object;
  shape: "ball" | "wall";
  /** Pixels on a side, 512 at most. */
  side: number;
  /** The moment shown, seconds: 0 when left out. */
  time?: number;
}

/** Free the worker after this long without work, ms. */
const IDLE_MS = 30_000;

interface Order {
  id: number;
  key: string;
  request: MaterialPictureRequest;
  done(image: ImageBitmap | null): void;
}

export class MaterialPictures {
  readonly #options: WorkerOptions & { wasmUrl?: string | URL; idleMs?: number };
  #worker: Worker | null = null;
  #ready = false;
  /** Crashes in a row: after two there are no pictures. */
  #crashes = 0;
  #serial = 0;
  #current: Order | null = null;
  #waiting: Order[] = [];
  #idle: ReturnType<typeof setTimeout> | null = null;

  constructor(options: WorkerOptions & { wasmUrl?: string | URL; idleMs?: number } = {}) {
    this.#options = options;
  }

  /**
   * A picture, or `null` when a newer one was asked for under the same `key` before its turn came, or when
   * there are none on this computer. Whoever gets it closes it.
   */
  picture(key: string, request: MaterialPictureRequest): Promise<ImageBitmap | null> {
    const old = this.#waiting.find((o) => o.key === key);
    if (old) {
      this.#waiting.splice(this.#waiting.indexOf(old), 1);
      old.done(null);
    }
    if (this.#crashes >= 2) return Promise.resolve(null);
    return new Promise((done) => {
      this.#waiting.push({ id: ++this.#serial, key, request, done });
      this.#next();
    });
  }

  /** Nothing more is wanted: what waits gets `null`. */
  close(): void {
    this.#stop();
    for (const o of [this.#current, ...this.#waiting.splice(0)]) o?.done(null);
    this.#current = null;
  }

  #stop(): void {
    this.#worker?.terminate();
    this.#worker = null;
    this.#ready = false;
    if (this.#idle !== null) clearTimeout(this.#idle);
    this.#idle = null;
  }

  #next(): void {
    if (this.#idle !== null) clearTimeout(this.#idle);
    this.#idle = null;
    if (this.#current !== null) return;
    if (this.#waiting.length === 0) {
      if (this.#worker) this.#idle = setTimeout(() => this.#stop(), this.#options.idleMs ?? IDLE_MS);
      return;
    }
    const worker = this.#worker ?? this.#start();
    if (!this.#ready) return;
    const order = this.#waiting.shift();
    if (order === undefined) return;
    this.#current = order;
    const { material, shape, side, time = 0 } = order.request;
    const text = JSON.stringify(material);
    const message: RenderWorkerRequest = {
      type: "material",
      id: order.id,
      material: text,
      shape,
      side: Math.round(side),
      time,
    };
    worker.postMessage(message);
  }

  #start(): Worker {
    const worker = newWorker(this.#options);
    this.#worker = worker;
    const crashed = () => {
      if (this.#worker !== worker) return;
      this.#crashes += 1;
      this.#stop();
      this.#current?.done(null);
      this.#current = null;
      if (this.#crashes >= 2) for (const o of this.#waiting.splice(0)) o.done(null);
      this.#next();
    };
    worker.onmessage = (e: MessageEvent<RenderWorkerMessage>) => {
      if (this.#worker !== worker) return;
      const m = e.data;
      if (m.type === "loaded") this.#ready = true;
      else if (m.type === "material") {
        this.#crashes = 0;
        if (this.#current?.id === m.id) {
          this.#current.done(m.image);
          this.#current = null;
        } else m.image?.close();
      } else if (m.type === "refused") {
        this.#crashes = 2;
        crashed();
        return;
      } else if (m.type === "crash") {
        crashed();
        return;
      }
      this.#next();
    };
    worker.onerror = (e) => {
      e.preventDefault();
      crashed();
    };
    worker.onmessageerror = crashed;
    worker.postMessage(loading(this.#options.wasmUrl));
    return worker;
  }
}
