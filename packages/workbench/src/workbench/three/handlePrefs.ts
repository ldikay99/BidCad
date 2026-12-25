/*
 * The handle on what is selected, remembered on this computer: what it is for (or that there is none)
 * and whose axes it has. The engine is told whenever it changes, and again when it starts anew.
 */

import type { HandleMode } from "@bidcad/protocol";
import { createJSONStorage, persist } from "zustand/middleware";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { safeStorage } from "../../state/ui.ts";
import { view3dRequest } from "./actions.ts";

export const HANDLE_STORAGE_KEY = "bidcad:handle";
/** In the order of their keys: Shift+1 to Shift+5. */
export const HANDLE_MODES = [
  "select",
  "move",
  "turn",
  "size",
  "all",
] as const satisfies readonly HandleMode[];

export interface HandlePrefs {
  mode: HandleMode;
  /** Along the axes of the object instead of those of the world. */
  ownAxes: boolean;
}

/** Keeps only valid values of the stored data; everything else is as usual. */
export function sanitizeHandle(persisted: unknown): HandlePrefs {
  const data = (typeof persisted === "object" && persisted !== null ? persisted : {}) as Record<
    string,
    unknown
  >;
  return {
    mode: HANDLE_MODES.find((m) => m === data.mode) ?? "all",
    ownAxes: data.ownAxes === true,
  };
}

const stores = new WeakMap<EngineSession, StoreApi<HandlePrefs>>();

/** The choices about the handle of this workbench. */
export function handlePrefsOf(session: EngineSession): StoreApi<HandlePrefs> {
  let store = stores.get(session);
  if (store === undefined) {
    store = createStore<HandlePrefs>()(
      persist(() => sanitizeHandle(null), {
        name: HANDLE_STORAGE_KEY,
        version: 1,
        storage: createJSONStorage(() => safeStorage),
        migrate: sanitizeHandle,
        merge: sanitizeHandle,
      }),
    );
    stores.set(session, store);
  }
  return store;
}

/** Tells a ready engine about the handle, now and whenever it changes. Returns the function that stops it. */
export function keepHandle(session: EngineSession): () => void {
  const store = handlePrefsOf(session);
  let sent = sanitizeHandle(null);
  const send = ({ mode, ownAxes }: HandlePrefs) => {
    if (mode === sent.mode && ownAxes === sent.ownAxes) return;
    sent = { mode, ownAxes };
    void view3dRequest(session, "view3d.handle", sent);
  };
  send(store.getState());
  return store.subscribe(send);
}
