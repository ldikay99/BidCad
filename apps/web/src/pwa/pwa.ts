import { createLaunchBuffer, type LaunchBuffer } from "@bidcad/workbench/shell";
import { captureInstallPrompt, type InstallResult } from "./install.ts";
import { consumeLaunchQueue, type LaunchQueueLike } from "./launch.ts";
import {
  type ContainerLike,
  canRegister,
  registerShellWorker,
  type ShellWorkerHandle,
} from "./registration.ts";
import { createPwaStore, type PwaStore } from "./store.ts";

/** Where the worker is served: the root, so its scope is the whole app. */
export const SERVICE_WORKER_URL = "/sw.js";

/** The standalone app's offline and install support, as the status bar and the page use it. */
export interface Pwa {
  readonly store: PwaStore;
  /** Files the operating system launched the installed app with (read by the workbench). */
  readonly launch: LaunchBuffer;
  install(): Promise<InstallResult>;
  applyUpdate(): void;
  /** Registers the worker, listens for the install offer and takes the launch queue. Idempotent. */
  start(env: PwaEnvironment): Promise<void>;
}

/** The browser pieces `start` uses, so tests can give fakes. */
export interface PwaEnvironment {
  /** A development server: no worker. */
  dev: boolean;
  secure: boolean;
  serviceWorker: ContainerLike | undefined;
  /** Receives `beforeinstallprompt` and `appinstalled`. */
  events: EventTarget;
  launchQueue: LaunchQueueLike | undefined;
  /** Resolves once the page has finished loading (the worker's precaching must not compete with it). */
  loaded: () => Promise<void>;
  reload: () => void;
}

/** The environment of the page this code runs in. */
export function browserEnvironment(): PwaEnvironment {
  const queue = (window as unknown as { launchQueue?: LaunchQueueLike }).launchQueue;
  return {
    dev: import.meta.env.DEV,
    secure: window.isSecureContext,
    serviceWorker:
      "serviceWorker" in navigator ? (navigator.serviceWorker as unknown as ContainerLike) : undefined,
    events: window,
    launchQueue: queue,
    loaded: () =>
      document.readyState === "complete"
        ? Promise.resolve()
        : new Promise((resolve) => window.addEventListener("load", () => resolve(), { once: true })),
    reload: () => window.location.reload(),
  };
}

export function createPwa(): Pwa {
  const store = createPwaStore();
  const launch = createLaunchBuffer();
  let worker: ShellWorkerHandle | null = null;
  let install: (() => Promise<InstallResult>) | null = null;
  let started: Promise<void> | null = null;
  return {
    store,
    launch,
    install: () => install?.() ?? Promise.resolve("unavailable"),
    applyUpdate: () => worker?.applyUpdate(),
    start(env) {
      started ??= (async () => {
        // The launch queue has to be taken at once: files wait in the buffer for the workbench.
        consumeLaunchQueue(env.launchQueue, launch);
        install = captureInstallPrompt(env.events, store).install;
        if (
          env.serviceWorker !== undefined &&
          canRegister({ dev: env.dev, secure: env.secure, hasApi: true })
        ) {
          await env.loaded();
          worker = await registerShellWorker(env.serviceWorker, store, {
            url: SERVICE_WORKER_URL,
            reload: env.reload,
          });
        }
      })();
      return started;
    },
  };
}

/** The one instance of the running app. */
export const pwa: Pwa = createPwa();
