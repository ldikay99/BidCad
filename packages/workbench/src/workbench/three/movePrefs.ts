/*
 * How the hand moves the 3D view, remembered on this computer: speeds, directions and what Q and E do, and
 * whether the walking bar is small and its hint was read. The engine is told whenever it changes.
 */

import type { Movement3d } from "@bidcad/protocol";
import { createJSONStorage, persist } from "zustand/middleware";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { safeStorage } from "../../state/ui.ts";
import { view3dRequest } from "./actions.ts";

export const MOVE_STORAGE_KEY = "bidcad:move3d";
export const SPEED = { min: 0.25, max: 3 } as const;

export const USUAL_MOVEMENT: Movement3d = {
  turn: 1,
  slide: 1,
  zoom: 1,
  look: 1,
  wheelBack: false,
  lookBack: false,
  sideKeys: "turn",
};

export interface MovePrefs {
  movement: Movement3d;
  barSmall: boolean;
  walkHintOff: boolean;
}

/** On a phone the bar begins small: the picture needs the room. */
const narrow = () => typeof matchMedia === "function" && matchMedia("(max-width: 639px)").matches;

/** Keeps only valid values of the stored data; everything else is as usual. */
export function sanitizeMove(persisted: unknown): MovePrefs {
  const data = (typeof persisted === "object" && persisted !== null ? persisted : {}) as Record<
    string,
    unknown
  >;
  const own = (typeof data.movement === "object" && data.movement !== null ? data.movement : {}) as Record<
    string,
    unknown
  >;
  const movement = { ...USUAL_MOVEMENT };
  for (const key of ["turn", "slide", "zoom", "look"] as const) {
    const v = own[key];
    if (typeof v === "number" && Number.isFinite(v))
      movement[key] = Math.min(SPEED.max, Math.max(SPEED.min, v));
  }
  for (const key of ["wheelBack", "lookBack"] as const)
    if (typeof own[key] === "boolean") movement[key] = own[key];
  if (own.sideKeys === "rise") movement.sideKeys = "rise";
  return {
    movement,
    barSmall: typeof data.barSmall === "boolean" ? data.barSmall : narrow(),
    walkHintOff: data.walkHintOff === true,
  };
}

const stores = new WeakMap<EngineSession, StoreApi<MovePrefs>>();

/** The choices about moving of this workbench. */
export function movePrefsOf(session: EngineSession): StoreApi<MovePrefs> {
  let store = stores.get(session);
  if (store === undefined) {
    store = createStore<MovePrefs>()(
      persist(() => sanitizeMove(null), {
        name: MOVE_STORAGE_KEY,
        version: 1,
        storage: createJSONStorage(() => safeStorage),
        migrate: sanitizeMove,
        merge: sanitizeMove,
      }),
    );
    stores.set(session, store);
  }
  return store;
}

/** Tells the engine how to move, now and whenever it changes. Returns the function that stops it. */
export function keepMovement(session: EngineSession): () => void {
  const store = movePrefsOf(session);
  let sent = USUAL_MOVEMENT;
  const send = ({ movement }: MovePrefs) => {
    if (movement === sent || JSON.stringify(movement) === JSON.stringify(sent)) return;
    sent = movement;
    void view3dRequest(session, "view3d.movement", movement);
  };
  send(store.getState());
  return store.subscribe(send);
}
