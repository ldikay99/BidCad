import { type Render3dOptions, type Render3dProgress, type RenderJob, render3d } from "@bidcad/engine-client";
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
  options: Render3dOptions;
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

export type Renderer3d = typeof render3d;

export interface RenderQueue {
  store: StoreApi<RenderState>;
  add(requests: readonly { label: string; options: Render3dOptions }[]): void;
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

export function createRenderQueue(session: EngineSession, render: Renderer3d): RenderQueue {
  const store = createStore<RenderState>()(() => ({ pictures: [] }));
  let job: { id: number; job: RenderJob } | null = null;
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
    const running = render(engine, picture.options);
    job = { id: picture.id, job: running };
    patch(picture.id, { status: "running", progress: running.progress });
    const offProgress = running.onProgress((progress) => patch(picture.id, { progress }));
    const offPreview = running.onPreview(({ image }) => {
      find(picture.id)?.preview?.close();
      patch(picture.id, { preview: image });
    });
    const done = () => {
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
export function renderQueueOf(session: EngineSession, render: Renderer3d = render3d): RenderQueue {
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
