import { createStore, type StoreApi } from "zustand/vanilla";

/** The 3D palettes that float beside the drawing without blocking it. */
export type ThreePanel = "components" | "materials" | "render" | "fromPlan" | "tours" | "storeys" | "colour";

export interface ThreeState {
  panel: ThreePanel | null;
  /** The card about moving in the 3D view was asked for with its "?" button. */
  help: boolean;
}

export type ThreeStore = StoreApi<ThreeState>;

export function createThreeStore(): ThreeStore {
  return createStore<ThreeState>()(() => ({ panel: null, help: false }));
}
