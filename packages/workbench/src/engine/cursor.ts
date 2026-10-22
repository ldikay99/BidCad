import type { Cursor } from "@bidcad/protocol";
import { createStore, type StoreApi } from "zustand/vanilla";

/**
 * The cursor position arrives at pointer rate, so it lives in its own store: only the coordinate
 * readout subscribes to it and nothing else re-renders while the pointer moves.
 */
export interface CursorState {
  cursor: Cursor | null;
}

export type CursorStore = StoreApi<CursorState>;

export function createCursorStore(): CursorStore {
  return createStore<CursorState>()(() => ({ cursor: null }));
}
