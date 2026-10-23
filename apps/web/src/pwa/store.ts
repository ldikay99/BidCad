/** What the app knows about being installed and working offline. */
export interface PwaState {
  /** This page can have a service worker (a secure context with the API, and a production build). */
  supported: boolean;
  /** The worker is installed and active: the app starts without a connection. */
  offlineReady: boolean;
  /** A newer build is installed and waits for the person to switch to it. */
  updateReady: boolean;
  /** The browser offers to install the app (Chromium's install prompt). */
  installable: boolean;
}

export const INITIAL_PWA_STATE: PwaState = {
  supported: false,
  offlineReady: false,
  updateReady: false,
  installable: false,
};

/** A minimal observable store (`useSyncExternalStore` shape); the app needs nothing bigger for four flags. */
export interface PwaStore {
  getState(): PwaState;
  subscribe(listener: () => void): () => void;
  set(patch: Partial<PwaState>): void;
}

export function createPwaStore(initial: PwaState = INITIAL_PWA_STATE): PwaStore {
  let state = initial;
  const listeners = new Set<() => void>();
  return {
    getState: () => state,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    set(patch) {
      const next = { ...state, ...patch };
      if (
        next.supported === state.supported &&
        next.offlineReady === state.offlineReady &&
        next.updateReady === state.updateReady &&
        next.installable === state.installable
      )
        return;
      state = next;
      for (const listener of listeners) listener();
    },
  };
}
