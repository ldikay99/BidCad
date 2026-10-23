import type { LaunchedFile } from "@bidcad/workbench/shell";
import { describe, expect, it, vi } from "vitest";
import { captureInstallPrompt, type InstallPromptEvent } from "./install.ts";
import { consumeLaunchQueue, isDrawing, type LaunchParams } from "./launch.ts";
import { createPwa, type PwaEnvironment } from "./pwa.ts";
import {
  type ContainerLike,
  canRegister,
  type RegistrationLike,
  registerShellWorker,
  type WorkerLike,
} from "./registration.ts";
import { createPwaStore } from "./store.ts";

/** A worker that moves through its states when the test says so. */
function fakeWorker(state = "installing") {
  const listeners: Array<() => void> = [];
  const worker = {
    state,
    messages: [] as unknown[],
    postMessage(message: unknown) {
      worker.messages.push(message);
    },
    addEventListener(_type: "statechange", listener: () => void) {
      listeners.push(listener);
    },
    become(next: string) {
      worker.state = next;
      for (const l of listeners) l();
    },
  };
  return worker satisfies WorkerLike & { become(next: string): void };
}

function fakeRegistration(
  initial: Partial<Pick<RegistrationLike, "installing" | "waiting" | "active">> = {},
) {
  const listeners: Array<() => void> = [];
  const registration = {
    installing: initial.installing ?? null,
    waiting: initial.waiting ?? null,
    active: initial.active ?? null,
    addEventListener(_type: "updatefound", listener: () => void) {
      listeners.push(listener);
    },
    found(worker: ReturnType<typeof fakeWorker>) {
      registration.installing = worker;
      for (const l of listeners) l();
    },
  };
  return registration;
}

function fakeContainer(registration: ReturnType<typeof fakeRegistration>, controlled: boolean) {
  const listeners: Array<() => void> = [];
  const container = {
    controller: controlled ? {} : null,
    registered: [] as Array<{ url: string; options: unknown }>,
    async register(url: string, options?: unknown) {
      container.registered.push({ url, options });
      return registration as RegistrationLike;
    },
    addEventListener(_type: "controllerchange", listener: () => void) {
      listeners.push(listener);
    },
    changeController() {
      container.controller = {};
      for (const l of listeners) l();
    },
  };
  return container satisfies ContainerLike & { changeController(): void };
}

describe("canRegister", () => {
  it("needs the API, a secure context and a production build", () => {
    expect(canRegister({ dev: false, secure: true, hasApi: true })).toBe(true);
    expect(canRegister({ dev: true, secure: true, hasApi: true })).toBe(false);
    expect(canRegister({ dev: false, secure: false, hasApi: true })).toBe(false);
    expect(canRegister({ dev: false, secure: true, hasApi: false })).toBe(false);
  });
});

describe("registerShellWorker", () => {
  it("registers /sw.js with the whole app as its scope and never reads the HTTP cache for it", async () => {
    const container = fakeContainer(fakeRegistration(), false);
    await registerShellWorker(container, createPwaStore(), { url: "/sw.js", reload: () => undefined });
    expect(container.registered).toEqual([
      { url: "/sw.js", options: { scope: "/", updateViaCache: "none" } },
    ]);
  });

  it("says the app is ready offline once the first worker is active, without offering an update", async () => {
    const worker = fakeWorker();
    const registration = fakeRegistration({ installing: worker });
    const store = createPwaStore();
    await registerShellWorker(fakeContainer(registration, false), store, {
      url: "/sw.js",
      reload: () => undefined,
    });
    expect(store.getState()).toMatchObject({ supported: true, offlineReady: false, updateReady: false });
    worker.become("installed");
    expect(store.getState().updateReady).toBe(false);
    registration.active = worker;
    registration.installing = null;
    worker.become("activated");
    expect(store.getState()).toMatchObject({ offlineReady: true, updateReady: false });
  });

  it("is ready offline at once when a worker of an earlier visit is running", async () => {
    const store = createPwaStore();
    const registration = fakeRegistration({ active: fakeWorker("activated") });
    await registerShellWorker(fakeContainer(registration, true), store, {
      url: "/sw.js",
      reload: () => undefined,
    });
    expect(store.getState()).toMatchObject({ offlineReady: true, updateReady: false });
  });

  it("offers the update when a newer build installs behind the running one, and applies it on request", async () => {
    const running = fakeWorker("activated");
    const registration = fakeRegistration({ active: running });
    const container = fakeContainer(registration, true);
    const store = createPwaStore();
    const reload = vi.fn();
    const handle = await registerShellWorker(container, store, { url: "/sw.js", reload });

    const next = fakeWorker("installing");
    registration.found(next);
    expect(store.getState().updateReady).toBe(false);
    registration.waiting = next;
    registration.installing = null;
    next.become("installed");
    expect(store.getState()).toMatchObject({ offlineReady: true, updateReady: true });

    // Nothing reloads by itself, not even when the new worker takes over.
    container.changeController();
    expect(reload).not.toHaveBeenCalled();

    handle?.applyUpdate();
    expect(next.messages).toEqual([{ type: "SKIP_WAITING" }]);
    container.changeController();
    expect(reload).toHaveBeenCalledTimes(1);
  });

  it("does not reload when the first worker takes over the page", async () => {
    const worker = fakeWorker();
    const registration = fakeRegistration({ installing: worker });
    const container = fakeContainer(registration, false);
    const reload = vi.fn();
    await registerShellWorker(container, createPwaStore(), { url: "/sw.js", reload });
    container.changeController();
    expect(reload).not.toHaveBeenCalled();
  });

  it("leaves the app working online when registration fails", async () => {
    const store = createPwaStore();
    const container: ContainerLike = {
      controller: null,
      register: () => Promise.reject(new Error("blocked")),
      addEventListener: () => undefined,
    };
    expect(
      await registerShellWorker(container, store, { url: "/sw.js", reload: () => undefined }),
    ).toBeNull();
    expect(store.getState()).toMatchObject({ supported: false, offlineReady: false });
  });

  it("applyUpdate does nothing when no build is waiting", async () => {
    const container = fakeContainer(fakeRegistration({ active: fakeWorker("activated") }), true);
    const reload = vi.fn();
    const handle = await registerShellWorker(container, createPwaStore(), { url: "/sw.js", reload });
    handle?.applyUpdate();
    container.changeController();
    expect(reload).not.toHaveBeenCalled();
  });
});

describe("install prompt", () => {
  function offer(outcome: "accepted" | "dismissed" = "accepted") {
    const event = new Event("beforeinstallprompt", { cancelable: true }) as InstallPromptEvent & {
      prompted: number;
    };
    event.prompted = 0;
    Object.assign(event, {
      prompt: () => {
        event.prompted += 1;
        return Promise.resolve();
      },
      userChoice: Promise.resolve({ outcome }),
    });
    return event;
  }

  it("holds the browser's offer back until the person asks, then shows the install dialog once", async () => {
    const target = new EventTarget();
    const store = createPwaStore();
    const controller = captureInstallPrompt(target, store);
    expect(await controller.install()).toBe("unavailable");
    const event = offer();
    target.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(store.getState().installable).toBe(true);
    expect(await controller.install()).toBe("accepted");
    expect(event.prompted).toBe(1);
    expect(store.getState().installable).toBe(false);
    expect(await controller.install()).toBe("unavailable");
  });

  it("reports a dismissed dialog, and drops the offer when the app gets installed", async () => {
    const target = new EventTarget();
    const store = createPwaStore();
    const controller = captureInstallPrompt(target, store);
    target.dispatchEvent(offer("dismissed"));
    expect(await controller.install()).toBe("dismissed");
    target.dispatchEvent(offer());
    expect(store.getState().installable).toBe(true);
    target.dispatchEvent(new Event("appinstalled"));
    expect(store.getState().installable).toBe(false);
    expect(await controller.install()).toBe("unavailable");
  });
});

describe("launch queue", () => {
  const handle = (name: string): LaunchedFile => ({
    kind: "file",
    name,
    getFile: () => Promise.resolve(new File([], name)),
  });

  it("recognizes DXF drawings by name, whatever the case", () => {
    expect(isDrawing(handle("plan.dxf"))).toBe(true);
    expect(isDrawing(handle("PLAN.DXF"))).toBe(true);
    expect(isDrawing(handle("plan.dwg"))).toBe(false);
    expect(isDrawing(handle("notes.txt"))).toBe(false);
  });

  it("buffers launched files until the workbench subscribes, then delivers new ones at once", async () => {
    const pwa = createPwa();
    const queue: { consumer: ((params: LaunchParams) => void) | null } = { consumer: null };
    const env = environment({ launchQueue: { setConsumer: (c) => (queue.consumer = c) } });
    await pwa.start(env);
    expect(queue.consumer).not.toBeNull();
    queue.consumer?.({ files: [handle("a.dxf"), handle("readme.txt")] });
    const received: string[][] = [];
    const stop = pwa.launch.subscribe((files) => received.push(files.map((f) => f.name)));
    expect(received).toEqual([["a.dxf"]]);
    queue.consumer?.({ files: [handle("b.dxf")] });
    expect(received).toEqual([["a.dxf"], ["b.dxf"]]);
    stop();
    queue.consumer?.({ files: [handle("c.dxf")] });
    expect(received).toHaveLength(2);
  });

  it("does nothing where the browser has no launch queue", () => {
    expect(consumeLaunchQueue(undefined, createPwa().launch)).toBe(false);
  });
});

function environment(overrides: Partial<PwaEnvironment> = {}): PwaEnvironment {
  return {
    dev: false,
    secure: true,
    serviceWorker: undefined,
    events: new EventTarget(),
    launchQueue: undefined,
    loaded: () => Promise.resolve(),
    reload: () => undefined,
    ...overrides,
  };
}

describe("createPwa", () => {
  it("registers the worker once the page has loaded, and only in a production build", async () => {
    const container = fakeContainer(fakeRegistration({ active: fakeWorker("activated") }), true);
    const pwa = createPwa();
    let loaded: () => void = () => undefined;
    const started = pwa.start(
      environment({
        serviceWorker: container,
        loaded: () => new Promise<void>((resolve) => (loaded = resolve)),
      }),
    );
    await Promise.resolve();
    expect(container.registered).toEqual([]);
    loaded();
    await started;
    expect(container.registered).toHaveLength(1);
    expect(pwa.store.getState().offlineReady).toBe(true);
    // Starting again changes nothing.
    await pwa.start(environment({ serviceWorker: container }));
    expect(container.registered).toHaveLength(1);

    const dev = createPwa();
    const devContainer = fakeContainer(fakeRegistration(), false);
    await dev.start(environment({ dev: true, serviceWorker: devContainer }));
    expect(devContainer.registered).toEqual([]);
    expect(dev.store.getState().supported).toBe(false);
  });

  it("has nothing to install or update until the browser says so", async () => {
    const pwa = createPwa();
    expect(await pwa.install()).toBe("unavailable");
    pwa.applyUpdate();
    expect(pwa.store.getState()).toEqual({
      supported: false,
      offlineReady: false,
      updateReady: false,
      installable: false,
    });
  });
});
