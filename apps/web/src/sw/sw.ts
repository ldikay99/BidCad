/*
 * The standalone app's service worker. Built by `vite/pwa.ts` into `/sw.js` as one classic script (same
 * origin, no imports, no inline code: it runs under a strict `script-src 'self'` / `worker-src 'self'`
 * policy). The embeddable workbench never registers it; only `src/pwa` of this app does.
 */
import { createShellWorker, type PrecacheManifest } from "./core.ts";

/** Replaced at build time with the precache list of the build being made. */
declare const __BIDCAD_PRECACHE__: PrecacheManifest;

interface ExtendableEventLike extends Event {
  waitUntil(work: Promise<unknown>): void;
}
interface FetchEventLike extends ExtendableEventLike {
  readonly request: Request;
  respondWith(response: Promise<Response> | Response): void;
}
interface MessageEventLike extends Event {
  readonly data: unknown;
}
interface WorkerScope {
  readonly caches: CacheStorage;
  readonly location: Location;
  readonly clients: { claim(): Promise<void> };
  skipWaiting(): Promise<void>;
  fetch(request: Request): Promise<Response>;
  addEventListener(type: "install" | "activate", listener: (event: ExtendableEventLike) => void): void;
  addEventListener(type: "fetch", listener: (event: FetchEventLike) => void): void;
  addEventListener(type: "message", listener: (event: MessageEventLike) => void): void;
}

const scope = self as unknown as WorkerScope;

const worker = createShellWorker({
  caches: scope.caches,
  fetch: (request) => scope.fetch(request),
  origin: scope.location.origin,
  manifest: __BIDCAD_PRECACHE__,
});

// The first install takes over at once; a later build waits for the person to accept the update (the page
// sends `SKIP_WAITING`), so a drawing is never reloaded under someone's hands.
scope.addEventListener("install", (event) => {
  event.waitUntil(worker.install());
});

scope.addEventListener("activate", (event) => {
  event.waitUntil(worker.activate().then(() => scope.clients.claim()));
});

// A request the worker does not handle is left to the browser; one it handles is answered from the cache or
// the network, and the copy it keeps of a network answer is written after answering (under `waitUntil`).
scope.addEventListener("fetch", (event) => {
  const response = worker.respond(event.request, (work) => event.waitUntil(work));
  if (response !== null) event.respondWith(response);
});

scope.addEventListener("message", (event) => {
  const data = event.data;
  if (typeof data === "object" && data !== null && (data as { type?: unknown }).type === "SKIP_WAITING") {
    void scope.skipWaiting();
  }
});
