import {
  CardShelf,
  measureVideo,
  renderVideo,
  type VideoCost,
  VideoError,
  type VideoJob,
  type VideoOptions,
  type VideoProgress,
  type VideoResult,
  type VideoStep,
} from "@bidcad/engine-client";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { tourPrefsOf, workOf } from "./tourPrefs.ts";

/*
 * Videos being made. They live beside the session, not in the palette: closing it lets them go on. One is made at
 * a time. A realistic one first makes an image to know how long all take, and waits for the person's yes.
 */

export interface TourVideo {
  id: number;
  /** The tour's name. */
  name: string;
  options: VideoOptions;
  step: VideoStep;
  status: "measuring" | "asking" | "running" | "done" | "failed" | "cancelled";
  cost: VideoCost | null;
  progress: VideoProgress | null;
  preview: ImageBitmap | null;
  /** `url`: the video in memory; `null` when it went to the file the person chose. */
  result: (VideoResult & { url: string | null }) | null;
  /** The file it goes to. */
  file: string | null;
  error: string | null;
}

export interface TourVideos {
  store: StoreApi<{ videos: readonly TourVideo[] }>;
  add(name: string, options: VideoOptions, step: VideoStep): void;
  /** Whether what a step takes for this tour was measured in this session. */
  isMeasured(tour: string, step: VideoStep): boolean;
  /** Make a few images of a video that may come, to know what its step takes here. */
  estimate(options: VideoOptions, step: VideoStep, signal: AbortSignal): Promise<void>;
  /** The person agreed to the time a realistic video takes. */
  start(id: number, file: FileSystemFileHandle | null): void;
  pause(id: number): void;
  resume(id: number): void;
  /** End it with the images it has. */
  finish(id: number): void;
  cancel(id: number): void;
  remove(id: number): void;
}

export interface VideoMakers {
  render: typeof renderVideo;
  measure: typeof measureVideo;
}

/** Finished videos kept in the list: each may be large. */
const KEPT = 6;

export function isRunning(v: TourVideo): boolean {
  return v.status === "running" || v.status === "measuring" || v.status === "asking";
}

function createTourVideos(session: EngineSession, makers: VideoMakers): TourVideos {
  const store = createStore<{ videos: readonly TourVideo[] }>()(() => ({ videos: [] }));
  const jobs = new Map<number, VideoJob>();
  const measures = new Map<number, AbortController>();
  let serial = 0;
  const measured = new Set<string>();
  const learn = (step: VideoStep, frameMs: number, startMs: number, o: VideoOptions) => {
    measured.add(`${o.tour} ${step}`);
    if (!(frameMs > 0)) return;
    const each = frameMs / workOf(o);
    tourPrefsOf(session).setState((s) => ({
      pace: { ...s.pace, [step]: each },
      starts: { ...s.starts, [step]: startMs },
    }));
  };
  /** A video that was made: its images took what is left of its time without the start, as far as that is known. */
  const learnFrom = (step: VideoStep, r: VideoResult, o: VideoOptions) => {
    if (r.frames === 0) return;
    const start = Math.min(tourPrefsOf(session).getState().starts[step] ?? 0, r.elapsedMs / 2);
    learn(step, (r.elapsedMs - start) / r.frames, start, o);
  };
  const find = (id: number) => store.getState().videos.find((v) => v.id === id);
  const patch = (id: number, change: Partial<TourVideo>) =>
    store.setState((s) => ({ videos: s.videos.map((v) => (v.id === id ? { ...v, ...change } : v)) }));
  const forget = (id: number) => {
    const v = find(id);
    v?.preview?.close();
    if (v?.result?.url) URL.revokeObjectURL(v.result.url);
    store.setState((s) => ({ videos: s.videos.filter((o) => o.id !== id) }));
  };
  const failed = (id: number, e: unknown) => {
    find(id)?.preview?.close();
    const cancelled = e instanceof VideoError && e.code === "cancelled";
    patch(id, {
      status: cancelled ? "cancelled" : "failed",
      preview: null,
      error: cancelled ? null : errorText(e),
    });
  };

  const start = (id: number, file: FileSystemFileHandle | null) => {
    const v = find(id);
    const engine = session.engine;
    if (v === undefined || engine === null || jobs.has(id)) return;
    const job = makers.render(engine, { ...v.options, file: file ?? v.options.file ?? null });
    jobs.set(id, job);
    patch(id, { status: "running", progress: job.progress, file: file?.name ?? v.file });
    const offs = [
      job.onProgress((progress) => patch(id, { progress })),
      job.onPreview((image) => {
        find(id)?.preview?.close();
        patch(id, { preview: image });
      }),
    ];
    const end = () => {
      for (const off of offs) off();
      jobs.delete(id);
      // The card is free for other work.
      v.options.keep?.drop();
    };
    job.result.then(
      (r) => {
        end();
        find(id)?.preview?.close();
        learnFrom(v.step, r, v.options);
        patch(id, {
          status: "done",
          preview: null,
          progress: job.progress,
          result: { ...r, url: r.blob === null ? null : URL.createObjectURL(r.blob) },
        });
      },
      (e: unknown) => {
        end();
        failed(id, e);
      },
    );
  };

  return {
    store,
    add(name, options, step) {
      const id = ++serial;
      const engine = session.engine;
      if (engine === null) return;
      const old = store.getState().videos.filter((v) => !isRunning(v));
      for (const v of old.slice(0, Math.max(0, old.length - KEPT + 1))) forget(v.id);
      const realistic = options.picture === "realistic";
      const video: TourVideo = {
        id,
        name,
        options,
        step,
        status: realistic ? "measuring" : "running",
        cost: null,
        progress: null,
        preview: null,
        result: null,
        file: options.file?.name ?? null,
        error: null,
      };
      store.setState((s) => ({ videos: [...s.videos, video] }));
      if (!realistic) {
        start(id, null);
        return;
      }
      // The scene stays on the card between the image that is measured and the video.
      video.options.keep ??= new CardShelf();
      const abort = new AbortController();
      measures.set(id, abort);
      makers
        .measure(engine, { ...video.options, signal: abort.signal })
        .then(
          (cost) => {
            learn(step, cost.frameMs, cost.startMs, options);
            patch(id, { status: "asking", cost });
          },
          (e: unknown) => failed(id, e),
        )
        .finally(() => measures.delete(id));
    },
    isMeasured: (tour, step) => measured.has(`${tour} ${step}`),
    async estimate(options, step, signal) {
      const engine = session.engine;
      if (engine === null) return;
      const cost = await makers.measure(engine, { ...options, signal });
      if (signal.aborted) return;
      if (!(cost.frameMs > 0)) throw new Error("The images that were made told no time.");
      learn(step, cost.frameMs, cost.startMs, options);
    },
    start,
    pause: (id) => jobs.get(id)?.pause(),
    resume: (id) => jobs.get(id)?.resume(),
    finish: (id) => jobs.get(id)?.finish(),
    cancel(id) {
      measures.get(id)?.abort();
      const job = jobs.get(id);
      if (job) job.cancel();
      else if (find(id)?.status === "asking") {
        find(id)?.options.keep?.drop();
        patch(id, { status: "cancelled" });
      }
    },
    remove(id) {
      const v = find(id);
      if (v !== undefined && !isRunning(v)) forget(id);
    },
  };
}

const all = new WeakMap<EngineSession, TourVideos>();

export function tourVideosOf(
  session: EngineSession,
  makers: VideoMakers = { render: renderVideo, measure: measureVideo },
): TourVideos {
  let videos = all.get(session);
  if (videos === undefined) {
    videos = createTourVideos(session, makers);
    all.set(session, videos);
  }
  return videos;
}

interface SavePicker {
  showSaveFilePicker?: (o: {
    suggestedName: string;
    types: { description: string; accept: Record<string, string[]> }[];
  }) => Promise<FileSystemFileHandle>;
}

export type FileChoice = { file: FileSystemFileHandle | null } | "cancelled";

/** A name that every system takes. */
export function videoFileName(tour: string, container: "mp4" | "webm"): string {
  const base = tour
    .replace(/[^\p{L}\p{N} _-]+/gu, "")
    .trim()
    .slice(0, 80);
  return `${base === "" ? "tour" : base}.${container}`;
}

/**
 * Ask where to write a video, straight from a click (the browser wants one). `file` is `null` where the
 * browser cannot write files: the video then waits in memory to be downloaded.
 */
export async function chooseVideoFile(
  session: EngineSession,
  tour: string,
  container: "mp4" | "webm",
  kind: string,
): Promise<FileChoice> {
  const show = session.localFiles ? (globalThis as unknown as SavePicker).showSaveFilePicker : undefined;
  if (show === undefined) return { file: null };
  try {
    const file = await show({
      suggestedName: videoFileName(tour, container),
      types: [{ description: kind, accept: { [`video/${container}`]: [`.${container}`] } }],
    });
    return { file };
  } catch (e) {
    return e instanceof DOMException && e.name === "AbortError" ? "cancelled" : { file: null };
  }
}

/** A length of time in the person's words: "2 h 5 min", "40 s". */
export function longTime(ms: number, locale: string): string {
  const unit = (n: number, u: "hour" | "minute" | "second") =>
    new Intl.NumberFormat(locale, {
      style: "unit",
      unit: u,
      unitDisplay: "short",
      maximumFractionDigits: 0,
    }).format(n);
  const seconds = Math.max(1, Math.round(ms / 1000));
  if (seconds < 90) return unit(seconds, "second");
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return unit(minutes, "minute");
  const [h, m] = [Math.floor(minutes / 60), minutes % 60];
  return m === 0 ? unit(h, "hour") : `${unit(h, "hour")} ${unit(m, "minute")}`;
}
