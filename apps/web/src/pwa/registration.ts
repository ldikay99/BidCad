import type { PwaStore } from "./store.ts";

/*
 * Registering the app's service worker and following it: the minimal shapes below are what the browser's
 * `ServiceWorkerContainer`, `ServiceWorkerRegistration` and `ServiceWorker` offer to this code, so a test
 * can drive it with fakes.
 */

export interface WorkerLike {
  readonly state: string;
  postMessage(message: unknown): void;
  addEventListener(type: "statechange", listener: () => void): void;
}

export interface RegistrationLike {
  readonly installing: WorkerLike | null;
  readonly waiting: WorkerLike | null;
  readonly active: WorkerLike | null;
  addEventListener(type: "updatefound", listener: () => void): void;
}

export interface ContainerLike {
  readonly controller: unknown;
  register(
    url: string,
    options?: { scope?: string; updateViaCache?: "none" | "all" | "imports" },
  ): Promise<RegistrationLike>;
  addEventListener(type: "controllerchange", listener: () => void): void;
}

export interface RegisterOptions {
  /** The worker's URL (same origin, at the root so its scope covers the app). */
  url: string;
  /** Reloads the page once the new worker has taken over (after the person accepted the update). */
  reload: () => void;
}

export interface ShellWorkerHandle {
  /** Switches to the waiting build: it takes over and the page reloads. */
  applyUpdate(): void;
}

/**
 * Where a service worker may run: the browser has the API, the page is a secure context (HTTPS or
 * localhost) and this is a production build (the dev server serves modules the worker cannot precache).
 */
export function canRegister(env: { dev: boolean; secure: boolean; hasApi: boolean }): boolean {
  return !env.dev && env.secure && env.hasApi;
}

/**
 * Registers the worker and keeps `store` up to date: `offlineReady` once a worker is active,
 * `updateReady` while a newer build waits behind a running one. Resolves to the handle that applies the
 * update, or `null` when registration failed (the app works online as before).
 */
export async function registerShellWorker(
  container: ContainerLike,
  store: PwaStore,
  options: RegisterOptions,
): Promise<ShellWorkerHandle | null> {
  let registration: RegistrationLike;
  try {
    registration = await container.register(options.url, { scope: "/", updateViaCache: "none" });
  } catch {
    store.set({ supported: false });
    return null;
  }
  store.set({ supported: true });

  // Only a page the new worker takes over because the person asked reloads; the first install claims the
  // page too (nothing to reload then).
  let applying = false;
  container.addEventListener("controllerchange", () => {
    if (applying) options.reload();
  });

  const sync = () => {
    const controlled = container.controller !== null && container.controller !== undefined;
    store.set({
      offlineReady: registration.active !== null && (controlled || registration.active.state === "activated"),
      updateReady: registration.waiting !== null && controlled,
    });
  };

  const follow = (worker: WorkerLike) => {
    worker.addEventListener("statechange", () => {
      if (worker.state === "installed" || worker.state === "activated") sync();
    });
  };

  registration.addEventListener("updatefound", () => {
    if (registration.installing !== null) follow(registration.installing);
  });
  if (registration.installing !== null) follow(registration.installing);
  sync();

  return {
    applyUpdate() {
      const waiting = registration.waiting;
      if (waiting === null) return;
      applying = true;
      waiting.postMessage({ type: "SKIP_WAITING" });
    },
  };
}
