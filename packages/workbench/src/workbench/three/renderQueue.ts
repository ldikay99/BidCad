import {
  CardShelf,
  Darkroom,
  type EngineApi,
  type PictureJob,
  type PictureOptions,
  type Render3dProgress,
  type RenderDevice,
  renderPicture,
  type StateDelta,
  withDpi,
} from "@bidcad/engine-client";
import { createStore, type StoreApi } from "zustand/vanilla";
import { activeDocument, type EngineSession } from "../../engine/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { encodePicture, type FileType } from "./fileTypes.ts";

/*
 * Pictures being made. They live beside the session, not in the panel: closing it lets them go on while
 * the person draws. One renders at a time, the rest wait their turn.
 */

export interface RenderPicture {
  id: number;
  /** What it shows ("Current view", a camera's name). */
  label: string;
  options: PictureOptions;
  /** Dots per inch when it is made for paper. */
  dpi: number | null;
  /** The drawing it is of: where it is, or its title when it was never saved. */
  drawing: string;
  /** The graphics card or the processor, once that is known. */
  device: RenderDevice | null;
  status: "queued" | "running" | "done" | "failed" | "cancelled";
  progress: Render3dProgress | null;
  /** The picture so far (closed when replaced). */
  preview: ImageBitmap | null;
  result: {
    blob: Blob;
    url: string;
    width: number;
    height: number;
    samples: number;
    grade: string;
    /** From where it was seen, when that is no camera of the drawing. */
    view: readonly number[] | null;
  } | null;
  /** Its light in the darkroom, so that its colour can change; `null` when it is no longer kept. */
  kept: number | null;
  /** What is done with that light now, as JSON (`render.grade`), and how it looks then when that is not `result`. */
  grade: string;
  small: ImageBitmap | null;
  error: string | null;
}

export interface PictureRequest {
  label: string;
  options: PictureOptions;
  dpi?: number | null;
}

/** The picture is there, but not the light it was made of. */
export class LightLost extends Error {
  override readonly name = "LightLost";
  constructor() {
    super("The light of this picture is gone: render it again for 16 bits or a transparent sky.");
  }
}

export interface RenderState {
  pictures: readonly RenderPicture[];
}

export type Renderer3d = typeof renderPicture;

export interface RenderQueue {
  store: StoreApi<RenderState>;
  add(requests: readonly PictureRequest[]): void;
  /** Make a picture once more from the drawing as it is now, seen from the same place. */
  again(id: number): void;
  pause(id: number): void;
  resume(id: number): void;
  /** Finish with the samples taken so far. */
  stop(id: number): void;
  cancel(id: number): void;
  /** Forget a finished picture (its memory too). */
  remove(id: number): void;
  /** Another grade (JSON) for a finished picture: nothing is rendered again. */
  setGrade(id: number, grade: string): void;
  /** A finished picture as a file, with the colours it has now; `quality` is a percent. */
  file(picture: RenderPicture, type: FileType, quality: number, transparent?: boolean): Promise<Blob>;
  /** Where the light of finished pictures is kept. */
  darkroom: Darkroom;
}

/** How many finished pictures are kept. */
const KEPT = 12;
/** The light of pictures takes eight bytes a pixel; that of the oldest goes to the disk beyond this. */
const LIGHT_BYTES = 256 * 1024 * 1024;
/** Longest side of a picture in its card, twice for fine screens. */
const SMALL = 800;
/** Pictures of more pixels are never shown whole: opened, they take four bytes for each. */
const LARGE = 1.2e7;

/** Whether only a small copy of it is shown (`small`), once that is there. */
export const isLarge = (p: { width: number; height: number }): boolean => p.width * p.height > LARGE;

/** Commands that move the view, write a file or change the colour of pictures: the model is as it was. */
const VIEW_COMMAND = /^(view3d|render\.(grade|look)$|-?view$|zoom|pan$|camera$|regen|redraw|q?save|saveas)/i;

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

/** What tells the drawing that is open from others. */
export function drawingOf(state: Parameters<typeof activeDocument>[0]): string {
  const doc = activeDocument(state);
  return doc?.path || doc?.title || "";
}

export function createRenderQueue(
  session: EngineSession,
  render: Renderer3d,
  darkroom = new Darkroom(),
): RenderQueue {
  const store = createStore<RenderState>()(() => ({ pictures: [] }));
  const { shelf, watch } = shelfOf(session);
  let job: { id: number; job: PictureJob } | null = null;
  let serial = 0;

  const patch = (id: number, change: Partial<RenderPicture>) =>
    store.setState((s) => ({ pictures: s.pictures.map((p) => (p.id === id ? { ...p, ...change } : p)) }));
  const find = (id: number) => store.getState().pictures.find((p) => p.id === id);

  const release = (p: RenderPicture) => {
    p.preview?.close();
    p.small?.close();
    if (p.kept !== null) darkroom.forget(p.kept);
    if (p.result !== null) URL.revokeObjectURL(p.result.url);
  };

  /** Put the light of the oldest pictures aside when it is more than this computer should hold. */
  const spare = () => {
    let bytes = 0;
    for (const p of [...store.getState().pictures].reverse()) {
      if (p.kept === null || p.result === null) continue;
      bytes += p.result.width * p.result.height * 8;
      if (bytes > LIGHT_BYTES) darkroom.putAside(p.kept);
    }
  };

  /** A small copy with the grade it has now, where the picture itself does not show it or is large. */
  const show = (id: number) => {
    const picture = find(id);
    if (picture === undefined || picture.kept === null || picture.result === null) return;
    const { grade } = picture;
    if (grade === picture.result.grade && !isLarge(picture.result)) {
      picture.small?.close();
      patch(id, { small: null });
      return;
    }
    darkroom.small(picture.kept, [grade], SMALL).then(
      ([image]) => {
        const now = find(id);
        if (image === undefined) return;
        if (now?.grade !== grade || now.kept === null) {
          image.close();
          return;
        }
        now.small?.close();
        patch(id, { small: image });
      },
      () => undefined,
    );
  };

  const next = () => {
    if (job !== null) return;
    const picture = store.getState().pictures.find((p) => p.status === "queued");
    if (picture === undefined) return;
    const engine = session.engine;
    if (engine === null) return;
    watch(engine);
    const running = render(engine, { ...picture.options, keep: shelf, light: true });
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
      ({ blob, image, width, height, samples, grade, light, view }) => {
        find(picture.id)?.preview?.close();
        image?.close();
        patch(picture.id, {
          status: "done",
          preview: null,
          progress: running.progress,
          result: { blob, url: URL.createObjectURL(blob), width, height, samples, grade, view },
          grade,
          kept: light === null ? null : darkroom.open(width, height, light),
        });
        if (isLarge({ width, height })) show(picture.id);
        spare();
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

  const queue: RenderQueue = {
    store,
    darkroom,
    async file({ result, kept, grade, dpi }, type, quality, transparent = false) {
      if (result === null) throw new Error("The picture is not finished.");
      if (kept === null) {
        // Without its light it cannot be all that was chosen: that is said, and nothing else is written.
        if (type === "png16" || transparent) throw new LightLost();
        const file = await encodePicture(result.blob, type, quality);
        return dpi ? withDpi(file, dpi) : file;
      }
      const plain = type === "png" && grade === result.grade && dpi === null && !transparent;
      if (plain) return result.blob;
      return darkroom.file(kept, grade, { format: type, quality, transparent, ...(dpi ? { dpi } : {}) });
    },
    again(id) {
      const p = find(id);
      if (p === undefined) return;
      const view = p.result?.view ?? null;
      const { view: _, ...options } = p.options;
      queue.add([
        { label: p.label, dpi: p.dpi, options: { ...options, ...(view === null ? {} : { view }) } },
      ]);
    },
    setGrade(id, grade) {
      const picture = find(id);
      if (picture === undefined || picture.kept === null || picture.grade === grade) return;
      patch(id, { grade });
      show(id);
    },
    add(requests) {
      const drawing = drawingOf(session.store.getState());
      const added: RenderPicture[] = requests.map((r) => ({
        id: ++serial,
        label: r.label,
        options: r.options,
        dpi: r.dpi ?? null,
        drawing,
        device: null,
        status: "queued",
        progress: null,
        preview: null,
        result: null,
        kept: null,
        grade: "",
        small: null,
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
  return queue;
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
