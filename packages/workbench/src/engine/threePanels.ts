import { createStore, type StoreApi } from "zustand/vanilla";

/** The 3D palettes that float beside the drawing without blocking it. */
export type ThreePanel = "components" | "materials" | "render" | "fromPlan" | "tours" | "storeys" | "colour";

export interface ThreeState {
  panel: ThreePanel | null;
  /** The card about moving in the 3D view was asked for with its "?" button. */
  help: boolean;
  /**
   * What is in use at the lower edge of the 3D view: how high its tools are, and how wide the ways to
   * move at its left (0: they are elsewhere), CSS pixels. `null` without a 3D view. What else lies over the
   * canvas keeps clear of both.
   */
  edge: { tools: number; left: number } | null;
}

export type ThreeStore = StoreApi<ThreeState>;

export function createThreeStore(): ThreeStore {
  return createStore<ThreeState>()(() => ({ panel: null, help: false, edge: null }));
}
