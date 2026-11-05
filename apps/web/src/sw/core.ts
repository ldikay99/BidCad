/*
 * The logic of the standalone app's service worker, free of the worker globals so it can be tested: the
 * worker (`sw.ts`) only wires it to the events. The app shell (HTML, scripts, styles, the engine's wasm and
 * worker, icons and the Latin fonts) is precached in a cache named after the build, so a new build never
 * serves half of an old one; HTML is network-first (a new build shows at once) and falls back to the cached
 * shell when there is no connection; hashed assets are cache-first.
 */

/** What the build puts in the worker: the files to precache, and the build's version. */
export interface PrecacheManifest {
  /** Names the cache; changes whenever any precached file changes. */
  version: string;
  /** Files without which the app cannot start offline: installing fails when one cannot be fetched. */
  required: readonly string[];
  /** Files that make it nicer (fonts): installing goes on without the ones that cannot be fetched. */
  optional: readonly string[];
}

export const CACHE_PREFIX = "bidcad-shell-";

/** The cache of one build. */
export function cacheName(version: string): string {
  return `${CACHE_PREFIX}${version}`;
}

/** The URL every page navigation falls back to: the app shell. */
export const SHELL_URL = "/";

/** Paths the worker never touches: the backend API (always the network). */
const NETWORK_ONLY = ["/api/"];

/** How long a navigation waits for the network before it uses the cached shell (a connection that hangs). */
export const NAVIGATION_TIMEOUT_MS = 4000;

export interface CacheLike {
  put(request: Request | string, response: Response): Promise<void>;
  match(request: Request | string, options?: { ignoreVary?: boolean }): Promise<Response | undefined>;
}

export interface CacheStorageLike {
  open(name: string): Promise<CacheLike>;
  keys(): Promise<string[]>;
  delete(name: string): Promise<boolean>;
}

export interface WorkerDeps {
  caches: CacheStorageLike;
  fetch: (request: Request) => Promise<Response>;
  /** The worker's own origin (`https://app.example`): only requests to it are handled. */
  origin: string;
  manifest: PrecacheManifest;
  /** Rejects after `ms` (so a hanging navigation can fall back to the cache); injectable for tests. */
  timeout?: (ms: number) => Promise<never>;
}

/** How a request is answered. */
export type Route = "navigate" | "asset" | "ignore";

/** Which strategy a request gets: page navigations, same-origin asset reads, or none (the browser's own). */
export function route(request: Request, origin: string): Route {
  if (request.method !== "GET") return "ignore";
  let url: URL;
  try {
    url = new URL(request.url);
  } catch {
    return "ignore";
  }
  if (url.origin !== origin) return "ignore";
  if (NETWORK_ONLY.some((p) => url.pathname.startsWith(p))) return "ignore";
  // A range request (media) is the browser's business: a cached full response would be the wrong answer.
  if (request.headers.has("range")) return "ignore";
  return request.mode === "navigate" ? "navigate" : "asset";
}

/** A response that may be kept: a complete, successful answer from this origin. */
function cacheable(response: Response): boolean {
  return response.status === 200 && response.type !== "opaque" && response.type !== "error";
}

function never(ms: number): Promise<never> {
  return new Promise((_, reject) => setTimeout(() => reject(new Error("timeout")), ms));
}

/**
 * Keeps the worker alive until `work` settles (the fetch event's `waitUntil`): a copy of an answer is
 * cached after the answer was given. It may throw when the event can no longer be extended.
 */
export type KeepAlive = (work: Promise<unknown>) => void;

export interface ShellWorker {
  /** Precaches the manifest into this build's cache. */
  install(): Promise<void>;
  /** Removes the caches of older builds. */
  activate(): Promise<void>;
  /**
   * The answer for a request, or `null` when the browser should handle it. The cache only ever helps:
   * when it cannot be opened or read the request goes to the network, and keeping a copy of an answer
   * (in the background, under `keep`) never delays or fails it. The answer only fails when the network
   * fails and the cache has nothing to give.
   */
  respond(request: Request, keep?: KeepAlive): Promise<Response> | null;
}

export function createShellWorker(deps: WorkerDeps): ShellWorker {
  const name = cacheName(deps.manifest.version);
  const timeout = deps.timeout ?? never;

  const absolute = (url: string) => new URL(url, deps.origin).href;
  const fetchFresh = (url: string) => deps.fetch(new Request(absolute(url), { cache: "reload" }));

  async function store(url: string): Promise<void> {
    const response = await fetchFresh(url);
    if (!cacheable(response)) throw new Error(`${url}: ${response.status}`);
    await (await deps.caches.open(name)).put(absolute(url), response);
  }

  /** This build's copy of `request`, or `undefined` when there is none or the cache cannot be read. */
  async function cached(request: Request | string): Promise<Response | undefined> {
    try {
      // Precached by URL, with no request headers: a live request (Accept-Encoding, Origin) must still match.
      return await (await deps.caches.open(name)).match(request, { ignoreVary: true });
    } catch {
      return undefined;
    }
  }

  /** Keep a copy of an answer, in the background: a cache that refuses it (quota, storage) changes nothing. */
  function remember(key: Request | string, copy: Response, keep: KeepAlive | undefined): void {
    const work = (async () => {
      try {
        await (await deps.caches.open(name)).put(key, copy);
      } catch {
        // The answer was given; only the offline copy is missing.
      }
    })();
    try {
      keep?.(work);
    } catch {
      // The event can no longer be extended: the copy is kept if the worker lives long enough.
    }
  }

  async function navigate(request: Request, keep: KeepAlive | undefined): Promise<Response> {
    try {
      const response = await Promise.race([deps.fetch(request), timeout(NAVIGATION_TIMEOUT_MS)]);
      // The newest shell is what a later offline start shows.
      if (cacheable(response) && new URL(request.url).pathname === SHELL_URL) {
        remember(absolute(SHELL_URL), response.clone(), keep);
      }
      return response;
    } catch (error) {
      const shell = await cached(absolute(SHELL_URL));
      if (shell !== undefined) return shell;
      throw error;
    }
  }

  async function asset(request: Request, keep: KeepAlive | undefined): Promise<Response> {
    const hit = await cached(request);
    if (hit !== undefined) return hit;
    const response = await deps.fetch(request);
    if (cacheable(response)) remember(request, response.clone(), keep);
    return response;
  }

  return {
    async install() {
      await Promise.all(deps.manifest.required.map(store));
      await Promise.allSettled(deps.manifest.optional.map(store));
    },
    async activate() {
      for (const key of await deps.caches.keys()) {
        if (key.startsWith(CACHE_PREFIX) && key !== name) await deps.caches.delete(key);
      }
    },
    respond(request, keep) {
      switch (route(request, deps.origin)) {
        case "navigate":
          return navigate(request, keep);
        case "asset":
          return asset(request, keep);
        case "ignore":
          return null;
      }
    },
  };
}
