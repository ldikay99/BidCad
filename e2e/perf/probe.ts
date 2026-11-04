// The measuring probe of the performance suite. It only observes: nothing in the app changes.
//
// - In the page (init script): canvas-host attribute changes (engine ready, revision, entity count), key
//   presses, file-input changes, every message from the engine worker (responses, frame statistics, GPU
//   state) and long animation frames of the main thread, all stamped on one clock.
// - In the engine worker (prepended to the worker module by a route): the duration of every animation
//   frame callback in which the renderer drew (a WebGL draw/clear or a WebGPU submit happened inside it).
//
// The clock is `performance.timeOrigin + performance.now()` (epoch milliseconds) in both, so page and
// worker times compare directly.

import type { Page, Worker } from "@playwright/test";

export interface AttrChange {
  readonly t: number;
  readonly name: string;
  readonly value: string | null;
}
export interface WorkerMessage {
  readonly t: number;
  readonly type: string;
  readonly frames?: number;
  readonly heapBytes?: number;
  readonly listBuilds?: number;
  readonly buildMs?: number;
  readonly state?: string;
  readonly backend?: string;
  readonly adapter?: string;
}
export interface LongFrame {
  readonly t: number;
  readonly duration: number;
  readonly blocking: number;
  /** The longest scripts of the frame: `invoker (function @ file) ms`, for diagnosis. */
  readonly scripts: string[];
}
export interface PageProbe {
  readonly origin: number;
  readonly attrs: AttrChange[];
  readonly keys: { t: number; key: string }[];
  readonly changes: number[];
  readonly msgs: WorkerMessage[];
  readonly loaf: LongFrame[];
}
/** A drawn worker frame: start (epoch ms) and CPU duration of its animation-frame callback. */
export interface Frame {
  readonly s: number;
  readonly d: number;
}

declare global {
  interface Window {
    __bcPerf?: PageProbe;
  }
}

const PAGE_PROBE = () => {
  const now = () => performance.timeOrigin + performance.now();
  const probe: PageProbe = {
    origin: performance.timeOrigin,
    attrs: [],
    keys: [],
    changes: [],
    msgs: [],
    loaf: [],
  };
  window.__bcPerf = probe;
  new MutationObserver((records) => {
    const t = now();
    for (const r of records) {
      const el = r.target as Element;
      if (r.attributeName === null || el.getAttribute("data-testid") !== "canvas-host") continue;
      probe.attrs.push({ t, name: r.attributeName, value: el.getAttribute(r.attributeName) });
    }
  }).observe(document, {
    subtree: true,
    attributes: true,
    attributeFilter: ["data-engine", "data-revision", "data-entities"],
  });
  addEventListener("keydown", (e) => probe.keys.push({ t: now(), key: e.key }), true);
  addEventListener(
    "change",
    (e) => {
      if ((e.target as HTMLInputElement | null)?.type === "file") probe.changes.push(now());
    },
    true,
  );
  const Base = window.Worker;
  window.Worker = class extends Base {
    constructor(url: string | URL, options?: WorkerOptions) {
      super(url, options);
      this.addEventListener("message", (e: MessageEvent) => {
        const d = e.data as Record<string, unknown> | null;
        if (d === null || typeof d !== "object" || typeof d.type !== "string") return;
        const m: Record<string, unknown> = { t: now(), type: d.type };
        for (const k of ["frames", "heapBytes", "listBuilds", "buildMs", "state", "backend", "adapter"]) {
          if (d[k] !== undefined) m[k] = d[k];
        }
        if (probe.msgs.length > 200_000) probe.msgs.splice(0, 100_000);
        probe.msgs.push(m as unknown as WorkerMessage);
      });
    }
  };
  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) {
        const entry = e as PerformanceEntry & {
          blockingDuration?: number;
          scripts?: { invoker: string; sourceFunctionName: string; sourceURL: string; duration: number }[];
        };
        const scripts = [...(entry.scripts ?? [])]
          .sort((a, b) => b.duration - a.duration)
          .slice(0, 3)
          .map(
            (x) =>
              `${x.invoker} (${x.sourceFunctionName} @ ${x.sourceURL.split("/").pop()}) ${Math.round(x.duration)}`,
          );
        probe.loaf.push({
          t: performance.timeOrigin + e.startTime,
          duration: e.duration,
          blocking: entry.blockingDuration ?? 0,
          scripts,
        });
      }
    }).observe({ type: "long-animation-frame", buffered: true });
  } catch {
    // Long animation frames are a Chromium feature; without them the blocking metric is missing.
  }
};

// Plain JavaScript: it is prepended to the built worker module as text. Every task the worker runs
// (animation frame, timer, message) is wrapped to note when it started; the first WebGL draw/clear or
// WebGPU submit inside a task opens a frame record at the task's start, closed when the task ends.
const WORKER_PROBE = `(() => {
  const now = () => performance.timeOrigin + performance.now();
  const frames = [];
  self.__bcFrames = frames;
  // Messages the worker posts (type, request id) and the tasks that handle requests, on the same clock.
  const posts = [];
  self.__bcPosts = posts;
  const post = self.postMessage.bind(self);
  self.postMessage = (message, ...rest) => {
    if (message && typeof message === "object" && typeof message.type === "string" && message.type !== "frame") {
      posts.push({ t: now(), type: message.type, id: typeof message.id === "number" ? message.id : null });
      if (posts.length > 200000) posts.splice(0, 100000);
    }
    return post(message, ...rest);
  };
  let taskStart = null;
  let open = null;
  const drew = () => {
    if (open !== null) return;
    open = { s: taskStart ?? now(), d: 0 };
  };
  // Every task of 20 ms or more, drawn or not: { s, d, kind } (diagnosis of a busy worker).
  const long = [];
  self.__bcLongTasks = long;
  const task = (fn, kind) => function (...args) {
    const outer = taskStart;
    if (outer === null) taskStart = now();
    try { return fn.apply(this, args); } finally {
      if (outer === null) {
        const d = now() - taskStart;
        if (d >= 20) {
          long.push({ s: taskStart, d, kind });
          if (long.length > 20000) long.splice(0, 10000);
        }
        if (open !== null) {
          open.d = now() - open.s;
          frames.push(open);
          if (frames.length > 200000) frames.splice(0, 100000);
          open = null;
        }
        taskStart = null;
      }
    }
  };
  const mark = (proto, names) => {
    if (!proto) return;
    for (const name of names) {
      const f = proto[name];
      if (typeof f !== "function") continue;
      proto[name] = function (...args) { drew(); return f.apply(this, args); };
    }
  };
  mark(self.WebGL2RenderingContext && self.WebGL2RenderingContext.prototype,
    ["drawArrays", "drawElements", "drawArraysInstanced", "drawElementsInstanced", "clear", "clearBufferfv"]);
  mark(self.GPUQueue && self.GPUQueue.prototype, ["submit"]);
  for (const name of ["requestAnimationFrame", "setTimeout", "setInterval"]) {
    const f = self[name];
    if (typeof f !== "function") continue;
    const bound = f.bind(self);
    self[name] = (cb, ...rest) => bound(typeof cb === "function" ? task(cb, name) : cb, ...rest);
  }
  const desc = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(self), "onmessage")
    ?? Object.getOwnPropertyDescriptor(self, "onmessage");
  if (desc && desc.set && desc.get) {
    Object.defineProperty(self, "onmessage", {
      configurable: true,
      get() { return desc.get.call(self); },
      set(fn) {
        const handler = typeof fn === "function"
          ? task(function (e) {
              const d = e && e.data;
              const request = d && typeof d === "object" && typeof d.method === "string";
              if (request) posts.push({ t: taskStart ?? now(), type: "request", id: d.id, method: d.method });
              return fn.call(this, e);
            }, "message")
          : fn;
        desc.set.call(self, handler);
      },
    });
  }
})();
`;

/** Install the page probe and the worker probe on `page` (before navigating). */
export async function installProbe(page: Page): Promise<void> {
  await page.addInitScript(PAGE_PROBE);
  await page.route(/\/assets\/worker-[\w-]+\.js$/, async (route) => {
    const response = await route.fetch();
    const body = `${WORKER_PROBE}\n${await response.text()}`;
    await route.fulfill({ response, body });
  });
}

export async function pageProbe(page: Page): Promise<PageProbe> {
  const probe = await page.evaluate(() => window.__bcPerf ?? null);
  if (probe === null) throw new Error("the page probe is not installed");
  return probe;
}

export function engineWorker(page: Page): Worker {
  const worker = page.workers().find((w) => /\/assets\/worker-[\w-]+\.js$/.test(w.url()));
  if (worker === undefined) throw new Error("the engine worker is not running");
  return worker;
}

/** A message the worker posted (`response`, `delta`, ...) or a request it started handling (`request`). */
export interface Post {
  readonly t: number;
  readonly type: string;
  readonly id: number | null;
  /** The request's method (`doc.open`, `cmd.line`, `input.pointer`, ...), for `request` entries. */
  readonly method?: string;
}

/** Worker posts and request starts at or after `since` (epoch ms). */
export async function workerPosts(page: Page, since = 0): Promise<Post[]> {
  return engineWorker(page).evaluate(
    (from) => ((self as unknown as { __bcPosts?: Post[] }).__bcPosts ?? []).filter((p: Post) => p.t >= from),
    since,
  );
}

/** A worker task of 20 ms or more (drawn or not): start, duration and what ran it. */
export interface LongTask {
  readonly s: number;
  readonly d: number;
  readonly kind: string;
}

/** Long worker tasks that started at or after `since` (epoch ms). */
export async function workerLongTasks(page: Page, since = 0): Promise<LongTask[]> {
  return engineWorker(page).evaluate(
    (from) =>
      ((self as unknown as { __bcLongTasks?: LongTask[] }).__bcLongTasks ?? []).filter(
        (t: LongTask) => t.s >= from,
      ),
    since,
  );
}

/** Drawn worker frames whose start is at or after `since` (epoch ms). */
export async function workerFrames(page: Page, since = 0): Promise<Frame[]> {
  return engineWorker(page).evaluate(
    (from) =>
      ((self as unknown as { __bcFrames?: Frame[] }).__bcFrames ?? []).filter((f: Frame) => f.s >= from),
    since,
  );
}

/** Epoch milliseconds now, on the page's clock. */
export async function pageNow(page: Page): Promise<number> {
  return page.evaluate(() => performance.timeOrigin + performance.now());
}

/** Resolves after the page has painted `n` more animation frames. */
export async function nextFrames(page: Page, n = 1): Promise<void> {
  await page.evaluate(async (count) => {
    for (let i = 0; i < count; i += 1)
      await new Promise((resolve) => requestAnimationFrame(() => resolve(null)));
  }, n);
}

/** Main-thread JavaScript heap in use (bytes), from the DevTools protocol. */
export async function jsHeapUsed(page: Page): Promise<number> {
  const cdp = await page.context().newCDPSession(page);
  try {
    await cdp.send("HeapProfiler.collectGarbage");
    await cdp.send("Performance.enable");
    const { metrics } = await cdp.send("Performance.getMetrics");
    return metrics.find((m) => m.name === "JSHeapUsedSize")?.value ?? Number.NaN;
  } finally {
    await cdp.detach();
  }
}

export function median(values: readonly number[]): number {
  if (values.length === 0) return Number.NaN;
  const s = [...values].sort((a, b) => a - b);
  const mid = Math.floor(s.length / 2);
  return s.length % 2 === 1 ? (s[mid] ?? Number.NaN) : ((s[mid - 1] ?? 0) + (s[mid] ?? 0)) / 2;
}

export function percentile(values: readonly number[], p: number): number {
  if (values.length === 0) return Number.NaN;
  const s = [...values].sort((a, b) => a - b);
  const at = Math.min(s.length - 1, Math.max(0, Math.ceil((p / 100) * s.length) - 1));
  return s[at] ?? Number.NaN;
}
