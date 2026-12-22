import { createStore, type StoreApi } from "zustand/vanilla";

/** The 3D palettes that float beside the drawing without blocking it. */
export type ThreePanel = "components" | "materials" | "render" | "fromPlan";

export interface ThreeState {
  panel: ThreePanel | null;
}

export type ThreeStore = StoreApi<ThreeState>;

export function createThreeStore(): ThreeStore {
  return createStore<ThreeState>()(() => ({ panel: null }));
}
