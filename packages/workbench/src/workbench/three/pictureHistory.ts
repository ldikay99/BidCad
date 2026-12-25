import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { NAMESPACE } from "../../recent/backend.ts";
import { isLarge, type RenderPicture, type RenderQueue, renderQueueOf } from "./renderQueue.ts";

/*
 * The last pictures of every drawing with their settings and a small thumbnail. It is kept in the browser and
 * never in the drawing, so the drawing does not get heavier; the pictures themselves are files of the person.
 */

export interface PastPicture {
  id: string;
  /** The drawing: where it is, or its title when it was never saved. */
  drawing: string;
  /** When it was finished, ms. */
  at: number;
  label: string;
  /** The handle of its camera; empty: the view of then. */
  camera: string;
  width: number;
  height: number;
  samples: number;
  denoise: boolean;
  hidden: boolean;
  dpi: number | null;
  /** From where it was seen, when that was no camera. */
  view: readonly number[] | null;
  /** What was done with its light, as JSON. */
  grade: string;
  /** A few kilobytes. */
  thumb: Blob | null;
}

/** How many are kept of one drawing, and in all. */
export const PER_DRAWING = 24;
export const IN_ALL = 200;
const THUMB_SIDE = 160;
const STORE = "pictures";

export interface HistoryStore {
  all(): Promise<PastPicture[]>;
  put(p: PastPicture): Promise<void>;
  remove(ids: readonly string[]): Promise<void>;
}

/** Those that are too many: the oldest of a drawing, then the oldest of all. */
export function surplus(all: readonly PastPicture[]): string[] {
  const newest = [...all].sort((a, b) => b.at - a.at);
  const seen = new Map<string, number>();
  const kept: PastPicture[] = [];
  const gone: string[] = [];
  for (const p of newest) {
    const n = (seen.get(p.drawing) ?? 0) + 1;
    seen.set(p.drawing, n);
    if (n > PER_DRAWING || kept.length >= IN_ALL) gone.push(p.id);
    else kept.push(p);
  }
  return gone;
}

const text = (v: unknown, most = 400) => (typeof v === "string" && v.length <= most ? v : null);
const count = (v: unknown) => (typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : null);

/** What was stored, or `null` when it is not what this version writes. */
export function pastPicture(value: unknown): PastPicture | null {
  if (typeof value !== "object" || value === null) return null;
  const v = value as Record<string, unknown>;
  const [id, drawing, label, camera, grade] = [
    text(v.id),
    text(v.drawing, 4000),
    text(v.label),
    text(v.camera),
    text(v.grade, 20_000),
  ];
  const [at, width, height, samples] = [count(v.at), count(v.width), count(v.height), count(v.samples)];
  if (id === null || drawing === null || label === null || camera === null || grade === null) return null;
  if (at === null || width === null || height === null || samples === null) return null;
  const view =
    Array.isArray(v.view) && v.view.length < 64 && v.view.every((n) => Number.isFinite(n)) ? v.view : null;
  const thumb = v.thumb instanceof Blob ? v.thumb : null;
  const [denoise, hidden, dpi] = [v.denoise !== false, v.hidden !== false, count(v.dpi)];
  return { id, drawing, at, label, camera, width, height, samples, denoise, hidden, dpi, view, grade, thumb };
}

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(`${NAMESPACE}pictures`, 1);
    request.onupgradeneeded = () => request.result.createObjectStore(STORE, { keyPath: "id" });
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("The browser keeps nothing here."));
    request.onblocked = () => reject(new Error("The browser keeps nothing here."));
  });
}

async function run<T>(mode: IDBTransactionMode, work: (s: IDBObjectStore) => IDBRequest<T> | null) {
  const db = await open();
  try {
    return await new Promise<T | undefined>((resolve, reject) => {
      const tx = db.transaction(STORE, mode);
      const request = work(tx.objectStore(STORE));
      tx.oncomplete = () => resolve(request?.result);
      tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("The browser keeps nothing here."));
    });
  } finally {
    db.close();
  }
}

export function browserHistory(): HistoryStore {
  return {
    all: async () =>
      ((await run<unknown[]>("readonly", (s) => s.getAll())) ?? []).flatMap((v) => pastPicture(v) ?? []),
    put: async (p) => void (await run("readwrite", (s) => s.put(p))),
    remove: async (ids) =>
      void (await run("readwrite", (s) => {
        for (const id of ids) s.delete(id);
        return null;
      })),
  };
}

/** A small JPEG of a picture. */
export async function thumbnail(picture: ImageBitmapSource): Promise<Blob | null> {
  try {
    const whole = await createImageBitmap(picture);
    const k = Math.min(1, THUMB_SIDE / Math.max(whole.width, whole.height));
    const canvas = new OffscreenCanvas(
      Math.max(1, Math.round(whole.width * k)),
      Math.max(1, Math.round(whole.height * k)),
    );
    const context = canvas.getContext("2d");
    if (context !== null) context.imageSmoothingQuality = "high";
    context?.drawImage(whole, 0, 0, canvas.width, canvas.height);
    whole.close();
    return await canvas.convertToBlob({ type: "image/jpeg", quality: 0.8 });
  } catch {
    return null;
  }
}

/** Remember a picture, and forget those that are too many. A browser that keeps nothing is no failure. */
export async function remember(store: HistoryStore, p: PastPicture): Promise<void> {
  try {
    await store.put(p);
    const gone = surplus(await store.all());
    if (gone.length > 0) await store.remove(gone);
  } catch {
    // The picture itself is there.
  }
}

/** The last pictures of this workbench, newest first. */
export class PictureHistory {
  readonly store: StoreApi<{ pictures: readonly PastPicture[] }> = createStore(() => ({
    pictures: [] as readonly PastPicture[],
  }));
  readonly #queue: RenderQueue;
  readonly #kept: HistoryStore;
  /** Pictures of the queue that are written down. */
  readonly #known = new Set<number>();

  constructor(queue: RenderQueue, kept: HistoryStore) {
    this.#queue = queue;
    this.#kept = kept;
    queue.store.subscribe(({ pictures }) => {
      for (const p of pictures) if (p.result !== null && !this.#known.has(p.id)) void this.#write(p);
    });
    void this.#read();
  }

  /** Make one of them again from the drawing as it is now. */
  again(p: PastPicture): void {
    this.#queue.add([
      {
        label: p.label,
        dpi: p.dpi,
        options: {
          width: p.width,
          height: p.height,
          samples: Math.max(1, Math.round(p.samples)),
          denoise: p.denoise,
          hidden: p.hidden,
          ...(p.camera !== "" ? { camera: p.camera } : p.view !== null ? { view: p.view } : {}),
        },
      },
    ]);
  }

  async forget(id: string): Promise<void> {
    this.store.setState((s) => ({ pictures: s.pictures.filter((p) => p.id !== id) }));
    await this.#kept.remove([id]).catch(() => undefined);
  }

  async #read(): Promise<void> {
    try {
      const pictures = (await this.#kept.all()).sort((a, b) => b.at - a.at);
      this.store.setState({ pictures });
    } catch {
      // This browser keeps nothing.
    }
  }

  async #thumb(p: RenderPicture, result: NonNullable<RenderPicture["result"]>): Promise<Blob | null> {
    if (p.kept === null || !isLarge(result)) return await thumbnail(result.blob);
    const [image] = await this.#queue.darkroom.small(p.kept, [result.grade], THUMB_SIDE).catch(() => []);
    if (image === undefined) return null;
    const small = await thumbnail(image);
    image.close();
    return small;
  }

  async #write(p: RenderPicture): Promise<void> {
    const { result, options } = p;
    if (result === null) return;
    this.#known.add(p.id);
    const past: PastPicture = {
      id: crypto.randomUUID(),
      drawing: p.drawing,
      at: Date.now(),
      label: p.label,
      camera: options.camera ?? "",
      width: result.width,
      height: result.height,
      samples: result.samples,
      denoise: options.denoise ?? true,
      hidden: options.hidden ?? true,
      dpi: p.dpi,
      view: result.view,
      grade: result.grade,
      thumb: await this.#thumb(p, result),
    };
    await remember(this.#kept, past);
    const gone = new Set(surplus([past, ...this.store.getState().pictures]));
    this.store.setState((s) => ({ pictures: [past, ...s.pictures].filter((q) => !gone.has(q.id)) }));
  }
}

const histories = new WeakMap<EngineSession, PictureHistory>();

export function pictureHistoryOf(session: EngineSession): PictureHistory {
  let own = histories.get(session);
  if (own === undefined) {
    own = new PictureHistory(renderQueueOf(session), browserHistory());
    histories.set(session, own);
  }
  return own;
}
