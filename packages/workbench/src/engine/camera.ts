import type { Camera3dInfo } from "@bidcad/protocol";
import { createStore, type StoreApi } from "zustand/vanilla";

/**
 * The 3D view's camera, apart from the rest of the engine state: it changes at most once per frame while
 * the person orbits or walks, and only what follows it (the view cube) subscribes, without rendering.
 */
export interface CameraState {
  camera: Camera3dInfo | null;
}

export type CameraStore = StoreApi<CameraState>;

export function createCameraStore(): CameraStore {
  return createStore<CameraState>()(() => ({ camera: null }));
}
