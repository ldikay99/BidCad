import type { Cursor, Point, View } from "@bidcad/protocol";
import { createStore, type StoreApi } from "zustand/vanilla";

/** A lasso being drawn on the canvas: its path in CSS pixels and whether it takes what it crosses. */
export interface LassoPath {
  points: readonly Point[];
  crossing: boolean;
}

/**
 * What changes at pointer rate lives in its own store, so only the overlays beside the cursor (the
 * coordinate readout, tooltips, dynamic input, the lasso) re-render while the pointer moves:
 * - `cursor`: the engine's answer to the last pointer move (snapped point, snap, tracking, grip);
 * - `view`: how drawing units map to canvas pixels (from the engine, when it changes);
 * - `pointer`: the pointer over the canvas in CSS pixels (`null` once it left);
 * - `lasso`: the lasso being drawn.
 */
export interface CursorState {
  cursor: Cursor | null;
  view: View | null;
  pointer: Point | null;
  lasso: LassoPath | null;
}

export type CursorStore = StoreApi<CursorState>;

export function createCursorStore(): CursorStore {
  return createStore<CursorState>()(() => ({ cursor: null, view: null, pointer: null, lasso: null }));
}
