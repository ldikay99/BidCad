import {
  CardShelf,
  type EngineApi,
  type PictureJob,
  type PictureOptions,
  type Render3dProgress,
  type RenderDevice,
  renderPicture,
  type StateDelta,
} from "@bidcad/engine-client";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { errorText } from "../dialogs/common/errors.ts";

/*
 * Pictures being made. They live beside the session, not in the panel: closing it lets them go on while
 * the person draws. One renders at a time, the rest wait their turn.
 */

export interface RenderPicture {
  id: number;
  /** What it shows ("Current view", a camera's name). */
  label: string;
  options: PictureOptions;
  /** The graphics card or the processor, once that is known. */
  device: RenderDevice | null;
  status: "queued" | "running" | "done" | "failed" | "cancelled";
  progress: Render3dProgress | null;
  /** The picture so far (closed when replaced). */
  preview: ImageBitmap | null;
  result: { blob: Blob; url: string; width: number; height: number; samples: number } | null;
  error: string | null;
}

export interface RenderState {
  pictures: readonly RenderPicture[];
}

export type Renderer3d = typeof renderPicture;

export interface RenderQueue {
  store: StoreApi<RenderState>;
  add(requests: readonly { label: string; options: PictureOptions }[]): void;
  pause(id: number): void;
  resume(id: number): void;
  /** Finish with the samples taken so far. */
  stop(id: number): void;
  cancel(id: number): void;
  /** Forget a finished picture (its memory too). */
  remove(id: number): void;
}

/** How many finished pictures are kept. */
const KEPT = 12;

/** Commands that move the view or write a file: the model is as it was. */
const VIEW_COMMAND = /^(view3d|-?view$|zoom|pan$|camera$|regen|redraw|q?save|saveas)/i;

/** Whether what a delta reports done can have changed the model. */
export function changesModel(d: StateDelta): boolean {
  return d.committed.some((c) => !VIEW_COMMAND.test(c.kind === "execute" ? c.id : c.name));
}

/**
 * The card keeps the scene of the last picture for the next: its memory is freed as soon as the drawing changes
 * or closes, or the engine stops. Returns what to call with the engine that pictures are made from.
 */
function freeOnChange(session: EngineSession, shelf: CardShelf): (engine: EngineApi) => void {
  let watched: EngineApi | null = null;
  session.store.subscribe((s, before) => {
    const closed = s.docs !== before.docs && before.docs.some((d) => !s.docs.some((o) => o.uid === d.uid));
    if (closed || s.status !== before.status) shelf.drop();
  });
  return (engine) => {
    if (watched === engine) return;
    watched = engine;
    engine.onDelta((d) => {
      if (changesModel(d)) shelf.drop();
    });
  };
}

const shelves = new WeakMap<EngineSession, { shelf: CardShelf; watch: (engine: EngineApi) => void }>();

/** The scene on the graphics card: the live view and the pictures of a workbench share one. */
export function shelfOf(session: EngineSession): { shelf: CardShelf; watch: (engine: EngineApi) => void } {
  let own = shelves.get(session);
  if (own === undefined) {
    const shelf = new CardShelf();
    own = { shelf, watch: freeOnChange(session, shelf) };
    shelves.set(session, own);
  }
  return own;
}

export function createRenderQueue(session: EngineSession, render: Renderer3d): RenderQueue {
  const store = createStore<RenderState>()(() => ({ pictures: [] }));
  const { shelf, watch } = shelfOf(session);
  let job: { id: number; job: PictureJob } | null = null;
  let serial = 0;

  const patch = (id: number, change: Partial<RenderPicture>) =>
    store.setState((s) => ({ pictures: s.pictures.map((p) => (p.id === id ? { ...p, ...change } : p)) }));
  const find = (id: number) => store.getState().pictures.find((p) => p.id === id);

  const release = (p: RenderPicture) => {
    p.preview?.close();
    if (p.result !== null) URL.revokeObjectURL(p.result.url);
  };

  const next = () => {
    if (job !== null) return;
    const picture = store.getState().pictures.find((p) => p.status === "queued");
    if (picture === undefined) return;
    const engine = session.engine;
    if (engine === null) return;
    watch(engine);
    const running = render(engine, { ...picture.options, keep: shelf });
    job = { id: picture.id, job: running };
    patch(picture.id, { status: "running", progress: running.progress });
    const offDevice = running.onDevice((device) => patch(picture.id, { device }));
    const offProgress = running.onProgress((progress) => patch(picture.id, { progress }));
    const offPreview = running.onPreview(({ image }) => {
      find(picture.id)?.preview?.close();
      patch(picture.id, { preview: image });
    });
    const done = () => {
      offDevice();
      offProgress();
      offPreview();
      job = null;
      next();
    };
    running.result.then(
      ({ blob, image, width, height, samples }) => {
        find(picture.id)?.preview?.close();
        image?.close();
        patch(picture.id, {
          status: "done",
          preview: null,
          progress: running.progress,
          result: { blob, url: URL.createObjectURL(blob), width, height, samples },
        });
        done();
      },
      (e: unknown) => {
        const cancelled = running.progress.state === "cancelled";
        patch(picture.id, {
          status: cancelled ? "cancelled" : "failed",
          progress: running.progress,
          error: cancelled ? null : errorText(e),
        });
        done();
      },
    );
  };

  const controls = (id: number) => (job?.id === id ? job.job : null);

  return {
    store,
    add(requests) {
      const added: RenderPicture[] = requests.map((r) => ({
        id: ++serial,
        label: r.label,
        options: r.options,
        device: null,
        status: "queued",
        progress: null,
        preview: null,
        result: null,
        error: null,
      }));
      let pictures = [...store.getState().pictures, ...added];
      // The oldest finished pictures make room.
      const finished = pictures.filter((p) => p.status !== "queued" && p.status !== "running");
      for (const old of finished.slice(0, Math.max(0, pictures.length - KEPT))) {
        release(old);
        pictures = pictures.filter((p) => p.id !== old.id);
      }
      store.setState({ pictures });
      next();
    },
    pause: (id) => controls(id)?.pause(),
    resume: (id) => controls(id)?.resume(),
    stop: (id) => controls(id)?.stop(),
    cancel(id) {
      const running = controls(id);
      if (running !== null) running.cancel();
      else patch(id, { status: "cancelled" });
    },
    remove(id) {
      const picture = find(id);
      if (picture === undefined || picture.status === "running") return;
      release(picture);
      store.setState((s) => ({ pictures: s.pictures.filter((p) => p.id !== id) }));
    },
  };
}

const queues = new WeakMap<EngineSession, RenderQueue>();

/** The render queue of this workbench. */
export function renderQueueOf(session: EngineSession, render: Renderer3d = renderPicture): RenderQueue {
  let queue = queues.get(session);
  if (queue === undefined) {
    queue = createRenderQueue(session, render);
    queues.set(session, queue);
  }
  return queue;
}

/** Seconds left, as "1:05". */
export function clockText(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}
