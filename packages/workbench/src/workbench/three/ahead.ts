import type { StoreApi } from "zustand";
import { useStore } from "zustand";
import { createStore } from "zustand/vanilla";
import { type EngineSession, useEngineSession, useEngineState } from "../../engine/index.ts";

/**
 * What the player will be like once the engine has done what it was asked. The engine draws, and may take a
 * while to answer; what the person pressed shows at once, and the engine's word counts again when it comes.
 */
export interface Ahead {
  tour: string;
  /** `null`: as the engine says. */
  playing: boolean | null;
  /** Where the playhead was put, seconds; `null`: where the engine says. */
  time: number | null;
}

const stores = new WeakMap<EngineSession, StoreApi<{ ahead: Ahead | null; sent: number }>>();

function storeOf(session: EngineSession) {
  let store = stores.get(session);
  if (store === undefined) {
    store = createStore(() => ({ ahead: null, sent: 0 }));
    stores.set(session, store);
  }
  return store;
}

export function aheadOf(session: EngineSession, tour: string | null): Ahead | null {
  const { ahead } = storeOf(session).getState();
  return ahead?.tour === tour ? ahead : null;
}

/** Shows what `send` asks for until it is answered; `send` resolves whether the engine did it. */
export async function goAhead(
  session: EngineSession,
  next: Ahead,
  send: () => Promise<boolean>,
): Promise<void> {
  const store = storeOf(session);
  const sent = store.getState().sent + 1;
  // Paused on the way to a moment: it still goes there.
  const time = next.time ?? (next.playing === false ? (aheadOf(session, next.tour)?.time ?? null) : null);
  store.setState({ ahead: { ...next, time }, sent });
  const done = await send();
  // Something was asked for after it.
  if (store.getState().sent !== sent) return;
  if (!done || time === null) {
    store.setState({ ahead: null });
    return;
  }
  // The picture with the new moment comes a little after the answer.
  store.setState({ ahead: { ...next, playing: null, time } });
  const stop = session.camera.subscribe(() => {
    stop();
    if (store.getState().sent === sent) store.setState({ ahead: null });
  });
}

/** Whether a tour plays, or will as soon as the engine gets to it. */
export function usePlaying(tour: string): boolean {
  const ahead = useStore(storeOf(useEngineSession()), (s) =>
    s.ahead?.tour === tour ? s.ahead.playing : null,
  );
  const playing = useEngineState((s) => s.view3d?.tour?.playing === true && s.view3d.tour.handle === tour);
  return ahead ?? playing;
}

/** Where the person has put the playhead while the engine is not there yet. */
export function usePut(tour: string): number | null {
  return useStore(storeOf(useEngineSession()), (s) => (s.ahead?.tour === tour ? s.ahead.time : null));
}
