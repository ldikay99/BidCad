import { describe, expect, it } from "vitest";
import {
  type CacheLike,
  type CacheStorageLike,
  cacheName,
  createShellWorker,
  type PrecacheManifest,
  route,
} from "./core.ts";

const ORIGIN = "https://bidcad.test";

/** A cache that keys requests by absolute URL, as the real one does. */
function fakeCaches(): CacheStorageLike & { stores: Map<string, Map<string, Response>> } {
  const stores = new Map<string, Map<string, Response>>();
  const key = (r: Request | string) => new URL(typeof r === "string" ? r : r.url, ORIGIN).href;
  return {
    stores,
    async open(name) {
      let store = stores.get(name);
      if (store === undefined) {
        store = new Map();
        stores.set(name, store);
      }
      const mine = store;
      const cache: CacheLike = {
        put: async (r, response) => void mine.set(key(r), response),
        // As the real cache does for a response that varies on a header the stored request did not have.
        match: async (r, options) => {
          if (typeof r !== "string" && r.headers.has("accept-encoding") && options?.ignoreVary !== true)
            return undefined;
          return mine.get(key(r))?.clone();
        },
      };
      return cache;
    },
    keys: async () => [...stores.keys()],
    delete: async (name) => stores.delete(name),
  };
}

const MANIFEST: PrecacheManifest = {
  version: "v1",
  required: ["/", "/assets/app-1.js", "/assets/engine-1.wasm"],
  optional: ["/fonts/sans-latin.woff2", "/fonts/missing.woff2"],
};

/** A network with these files; anything else is a 404. `offline` makes every request fail. */
function network(files: Record<string, string | undefined>) {
  const state = { offline: false, requests: [] as string[] };
  const fetch = async (request: Request): Promise<Response> => {
    state.requests.push(new URL(request.url).pathname + new URL(request.url).search);
    if (state.offline) throw new TypeError("Failed to fetch");
    const body = files[new URL(request.url).pathname];
    return body === undefined
      ? new Response("not found", { status: 404 })
      : new Response(body, { status: 200 });
  };
  return { state, fetch };
}

function setup(files: Record<string, string | undefined>, manifest: PrecacheManifest = MANIFEST) {
  const caches = fakeCaches();
  const net = network(files);
  const worker = createShellWorker({
    caches,
    fetch: net.fetch,
    origin: ORIGIN,
    manifest,
    timeout: () => new Promise<never>(() => undefined),
  });
  return { caches, net, worker };
}

const FILES = {
  "/": "<html>v1</html>",
  "/assets/app-1.js": "app",
  "/assets/engine-1.wasm": "wasm",
  "/fonts/sans-latin.woff2": "font",
};

const get = (path: string, init: RequestInit = {}) => new Request(`${ORIGIN}${path}`, init);
const navigation = (path = "/") => {
  const request = get(path);
  // `mode` cannot be set to "navigate" by script: stand in for what the browser sends.
  return Object.defineProperty(request, "mode", { value: "navigate" }) as Request;
};

describe("install", () => {
  it("precaches the required files and the optional ones that exist, in a cache named after the build", async () => {
    const { caches, worker } = setup(FILES);
    await worker.install();
    const store = caches.stores.get(cacheName("v1"));
    expect([...(store?.keys() ?? [])].sort()).toEqual(
      [
        `${ORIGIN}/`,
        `${ORIGIN}/assets/app-1.js`,
        `${ORIGIN}/assets/engine-1.wasm`,
        `${ORIGIN}/fonts/sans-latin.woff2`,
      ].sort(),
    );
  });

  it("fails when a required file cannot be fetched, so a broken build never takes over", async () => {
    const { worker } = setup({ ...FILES, "/assets/engine-1.wasm": undefined });
    await expect(worker.install()).rejects.toThrow(/engine-1\.wasm/);
  });

  it("asks the network, not the HTTP cache, for each file", async () => {
    const seen: string[] = [];
    const caches = fakeCaches();
    const worker = createShellWorker({
      caches,
      origin: ORIGIN,
      manifest: { version: "v1", required: ["/"], optional: [] },
      fetch: async (request) => {
        seen.push(request.cache);
        return new Response("x");
      },
    });
    await worker.install();
    expect(seen).toEqual(["reload"]);
  });
});

describe("activate", () => {
  it("removes the caches of older builds and nothing else", async () => {
    const { caches, worker } = setup(FILES);
    await caches.open(cacheName("old"));
    await caches.open("someone-else");
    await worker.install();
    await worker.activate();
    expect([...caches.stores.keys()].sort()).toEqual([cacheName("v1"), "someone-else"].sort());
  });
});

describe("routing", () => {
  it("handles GET requests of this origin and leaves everything else to the browser", () => {
    expect(route(get("/assets/app-1.js"), ORIGIN)).toBe("asset");
    expect(route(navigation("/anything"), ORIGIN)).toBe("navigate");
    expect(route(get("/x", { method: "POST", body: "a" }), ORIGIN)).toBe("ignore");
    expect(route(new Request("https://elsewhere.test/x.js"), ORIGIN)).toBe("ignore");
    expect(route(get("/api/v1/drawings"), ORIGIN)).toBe("ignore");
    expect(route(get("/media.mp4", { headers: { range: "bytes=0-9" } }), ORIGIN)).toBe("ignore");
  });
});

describe("assets", () => {
  it("serve precached files from the cache without the network", async () => {
    const { worker, net } = setup(FILES);
    await worker.install();
    net.state.requests.length = 0;
    const response = await worker.respond(get("/assets/app-1.js"));
    expect(await response?.text()).toBe("app");
    expect(net.state.requests).toEqual([]);
  });

  it("match a precached file whatever headers the live request carries (Vary)", async () => {
    const { worker, net } = setup(FILES);
    await worker.install();
    net.state.requests.length = 0;
    const live = get("/assets/app-1.js", { headers: { "accept-encoding": "gzip, br" } });
    expect(await (await worker.respond(live))?.text()).toBe("app");
    expect(net.state.requests).toEqual([]);
  });

  it("fetch a file that was not precached, keep a good answer and never keep a failure", async () => {
    const { worker, net } = setup({ ...FILES, "/assets/lazy.js": "lazy" });
    await worker.install();
    const kept: Promise<unknown>[] = [];
    const keep = (work: Promise<unknown>) => void kept.push(work);
    expect(await (await worker.respond(get("/assets/lazy.js"), keep))?.text()).toBe("lazy");
    // The copy is written under the fetch event's waitUntil, after the answer.
    expect(kept).toHaveLength(1);
    await Promise.all(kept);
    net.state.requests.length = 0;
    expect(await (await worker.respond(get("/assets/lazy.js")))?.text()).toBe("lazy");
    expect(net.state.requests).toEqual([]);
    const missing = await worker.respond(get("/assets/gone.js"));
    expect(missing?.status).toBe(404);
    net.state.requests.length = 0;
    await worker.respond(get("/assets/gone.js"));
    expect(net.state.requests).toEqual(["/assets/gone.js"]);
  });

  it("answer from the cache while offline", async () => {
    const { worker, net } = setup(FILES);
    await worker.install();
    net.state.offline = true;
    expect(await (await worker.respond(get("/assets/engine-1.wasm")))?.text()).toBe("wasm");
  });
});

describe("navigations", () => {
  it("are network-first: what the server says now is shown, and kept for the next offline start", async () => {
    const files: Record<string, string> = { ...FILES };
    const { worker, net } = setup(files);
    await worker.install();
    net.state.requests.length = 0;
    files["/"] = "<html>v2</html>";
    const kept: Promise<unknown>[] = [];
    const keep = (work: Promise<unknown>) => void kept.push(work);
    expect(await (await worker.respond(navigation("/"), keep))?.text()).toBe("<html>v2</html>");
    expect(net.state.requests).toEqual(["/"]);
    await Promise.all(kept);
    net.state.offline = true;
    expect(await (await worker.respond(navigation("/")))?.text()).toBe("<html>v2</html>");
  });

  it("fall back to the cached shell when there is no connection, for any page of the app", async () => {
    const { worker, net } = setup(FILES);
    await worker.install();
    net.state.offline = true;
    expect(await (await worker.respond(navigation("/")))?.text()).toBe("<html>v1</html>");
    expect(await (await worker.respond(navigation("/some/page?x=1")))?.text()).toBe("<html>v1</html>");
  });

  it("fall back to the shell when the network hangs", async () => {
    const caches = fakeCaches();
    const net = network(FILES);
    const worker = createShellWorker({
      caches,
      fetch: net.fetch,
      origin: ORIGIN,
      manifest: MANIFEST,
      timeout: () => Promise.reject(new Error("timeout")),
    });
    await worker.install();
    const hanging = createShellWorker({
      caches,
      fetch: () => new Promise<Response>(() => undefined),
      origin: ORIGIN,
      manifest: MANIFEST,
      timeout: () => Promise.reject(new Error("timeout")),
    });
    expect(await (await hanging.respond(navigation("/")))?.text()).toBe("<html>v1</html>");
  });

  it("fail like the network does when there is no shell to show yet", async () => {
    const { worker, net } = setup(FILES);
    net.state.offline = true;
    await expect(worker.respond(navigation("/"))).rejects.toThrow("Failed to fetch");
  });

  it("do not store a failing page as the shell", async () => {
    const { worker, caches } = setup({ ...FILES, "/": undefined });
    const response = await worker.respond(navigation("/"));
    expect(response?.status).toBe(404);
    expect(caches.stores.get(cacheName("v1"))?.has(`${ORIGIN}/`) ?? false).toBe(false);
  });
});

/** Caches that fail the way browser storage can (quota, a cache deleted by a newer build, I/O errors). */
function brokenCaches(
  inner: CacheStorageLike,
  fail: { open?: boolean; match?: boolean; put?: boolean },
): CacheStorageLike {
  return {
    async open(name) {
      if (fail.open === true) throw new DOMException("The operation is insecure.", "SecurityError");
      const cache = await inner.open(name);
      return {
        put: async (r, response) => {
          if (fail.put === true) throw new DOMException("Quota exceeded", "QuotaExceededError");
          return cache.put(r, response);
        },
        match: async (r, options) => {
          if (fail.match === true) throw new DOMException("Cache read failed", "UnknownError");
          return cache.match(r, options);
        },
      };
    },
    keys: () => inner.keys(),
    delete: (name) => inner.delete(name),
  };
}

describe("a cache that fails never fails a request the network can answer", () => {
  const font = "/fonts/LiberationSerif-Regular.ttf";
  const files = { ...FILES, [font]: "serif" };

  for (const fail of [{ open: true }, { match: true }, { put: true }, { match: true, put: true }]) {
    it(`assets and navigations go to the network (${Object.keys(fail).join(" + ")} fails)`, async () => {
      const net = network(files);
      const worker = createShellWorker({
        caches: brokenCaches(fakeCaches(), fail),
        fetch: net.fetch,
        origin: ORIGIN,
        manifest: MANIFEST,
        timeout: () => new Promise<never>(() => undefined),
      });
      const kept: Promise<unknown>[] = [];
      const keep = (work: Promise<unknown>) => void kept.push(work);
      // A font asked for by a page and by a worker (the export worker fetches fonts by URL too).
      const page = await worker.respond(get(font), keep);
      const fromWorker = await worker.respond(get(font, { mode: "cors" }), keep);
      expect(await page?.text()).toBe("serif");
      expect(await fromWorker?.text()).toBe("serif");
      expect(await (await worker.respond(navigation("/"), keep))?.text()).toBe("<html>v1</html>");
      // Keeping the copies settles, whatever the cache did.
      await expect(Promise.all(kept)).resolves.toBeDefined();
    });
  }

  it("a copy that cannot be written does not delay the answer", async () => {
    const net = network(files);
    let release: () => void = () => undefined;
    const slow: CacheStorageLike = {
      ...fakeCaches(),
      async open() {
        return {
          match: async () => undefined,
          put: () => new Promise<void>((resolve) => (release = resolve)),
        };
      },
    };
    const worker = createShellWorker({ caches: slow, fetch: net.fetch, origin: ORIGIN, manifest: MANIFEST });
    const kept: Promise<unknown>[] = [];
    const response = await worker.respond(get(font), (work) => void kept.push(work));
    expect(await response?.text()).toBe("serif");
    expect(kept).toHaveLength(1);
    release();
    await Promise.all(kept);
  });

  it("an event that can no longer be extended does not fail the answer", async () => {
    const { worker } = setup(files);
    const keep = () => {
      throw new DOMException("The event is no longer active.", "InvalidStateError");
    };
    expect(await (await worker.respond(get(font), keep))?.text()).toBe("serif");
  });

  it("only a failing network with nothing cached fails, as the network itself would", async () => {
    const net = network(files);
    net.state.offline = true;
    const worker = createShellWorker({
      caches: brokenCaches(fakeCaches(), { open: true }),
      fetch: net.fetch,
      origin: ORIGIN,
      manifest: MANIFEST,
    });
    await expect(worker.respond(get(font))).rejects.toThrow("Failed to fetch");
  });
});

describe("what the browser keeps", () => {
  it("never answers a request it does not handle", () => {
    const { worker } = setup(FILES);
    expect(worker.respond(get("/api/v1/x"))).toBeNull();
    expect(worker.respond(new Request("https://elsewhere.test/a.js"))).toBeNull();
  });
});
