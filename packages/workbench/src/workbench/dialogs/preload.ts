import { type ComponentType, type LazyExoticComponent, lazy } from "react";

/**
 * Lazily loaded dialogs that can be loaded ahead of time.
 *
 * A plain `React.lazy` component suspends the first time it renders, even when its module is already in
 * memory: React commits the Suspense fallback and then holds the real content back for its reveal throttle
 * (about 300 ms), so a dialog's first opening felt slow although its code took a few milliseconds to load
 * (measured by the performance suite, docs/performance.md). A `preloadable` component renders at once when
 * its module was loaded before (by `preload()`), and loads on demand as before otherwise.
 */

type Module<P extends object> = { default: ComponentType<P> };

export interface Preloadable<P extends object> {
  readonly Component: LazyExoticComponent<ComponentType<P>>;
  /** Loads the module once; resolves when it is in memory. Never rejects (a failed load is retried on use). */
  preload(): Promise<void>;
  /** Whether the module is in memory (the component renders without suspending). */
  readonly loaded: boolean;
}

export function preloadable<P extends object>(load: () => Promise<Module<P>>): Preloadable<P> {
  let module: Module<P> | null = null;
  let loading: Promise<Module<P>> | null = null;
  const start = (): Promise<Module<P>> => {
    loading ??= load().then(
      (m) => {
        module = m;
        return m;
      },
      (error: unknown) => {
        // Forget the failure so the next attempt loads again.
        loading = null;
        throw error;
      },
    );
    return loading;
  };
  const Component = lazy<ComponentType<P>>(() => {
    const ready = module;
    if (ready === null) return start();
    // A thenable that answers synchronously: React.lazy reads it in the same render, so nothing suspends.
    // biome-ignore lint/suspicious/noThenProperty: the synchronous thenable is the point (see above).
    const now = { then: (resolve: (m: Module<P>) => void) => resolve(ready) };
    return now as unknown as Promise<Module<P>>;
  });
  return {
    Component,
    preload: () =>
      start().then(
        () => undefined,
        () => undefined,
      ),
    get loaded() {
      return module !== null;
    },
  };
}

/** Runs `task` when the main thread is idle (or soon, without idle callbacks); returns a canceller. */
export type IdleScheduler = (task: () => void) => () => void;

export const whenIdle: IdleScheduler = (task) => {
  if (typeof requestIdleCallback === "function") {
    const id = requestIdleCallback(task, { timeout: 2_000 });
    return () => cancelIdleCallback(id);
  }
  const id = setTimeout(task, 200);
  return () => clearTimeout(id);
};

/**
 * Loads `items` one at a time, each in its own idle period, so loading never competes with input. Returns a
 * function that stops what is not loaded yet.
 */
export function preloadWhenIdle(
  items: readonly { preload(): Promise<void> }[],
  schedule: IdleScheduler = whenIdle,
): () => void {
  let stopped = false;
  let cancel: () => void = () => undefined;
  const next = (index: number): void => {
    const item = items[index];
    if (stopped || item === undefined) return;
    cancel = schedule(() => {
      void item.preload().then(() => next(index + 1));
    });
  };
  next(0);
  return () => {
    stopped = true;
    cancel();
  };
}

/** Whether ahead-of-time loading is welcome: not when the person asked the browser to save data. */
export function preloadAllowed(): boolean {
  const connection = (
    globalThis.navigator as (Navigator & { connection?: { saveData?: boolean } }) | undefined
  )?.connection;
  return connection?.saveData !== true;
}
