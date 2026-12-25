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
 * - `finger`: where a finger is, which covers what is beside it (`null` for a mouse); in the 3D view, where a
 *   finger turns the view, it is no `pointer`;
 * - `lasso`: the lasso being drawn.
 */
export interface CursorState {
  cursor: Cursor | null;
  view: View | null;
  pointer: Point | null;
  finger: Point | null;
  lasso: LassoPath | null;
}

export type CursorStore = StoreApi<CursorState>;

export function createCursorStore(): CursorStore {
  return createStore<CursorState>()(() => ({
    cursor: null,
    view: null,
    pointer: null,
    finger: null,
    lasso: null,
  }));
}
