import type { JsonValue } from "@bidcad/engine-client";
import type { View3dMode } from "@bidcad/protocol";
import type { StoreApi } from "zustand/vanilla";
import type { EngineSession, EngineState } from "../../engine/index.ts";
import { MODE_STYLES, type ModePrefs, type StyledMode, UI_DEFAULTS, type UiState } from "../../state/ui.ts";

/** The modes of the 3D view, from the lightest for the computer to the most realistic. */
export const MODES: readonly View3dMode[] = ["wireframe", "solid", "materials", "rendered"];

const same = (a: ModePrefs, b: ModePrefs) =>
  a.mode === b.mode && a.wireframe === b.wireframe && a.solid === b.solid && a.materials === b.materials;

/**
 * Remembers the mode of the 3D view, and the style each one was used with, among the other preferences, and
 * gives them to every engine that starts. Returns the function that stops.
 */
export function keepMode(session: EngineSession, ui: StoreApi<UiState>): () => void {
  /** `told`: the engine that runs knows the preferences, so what it says is what the person chose. */
  let phase: "waiting" | "telling" | "told" = "waiting";
  const start = async () => {
    const own = ui.getState().mode3d;
    const send = (params: JsonValue) =>
      session.call("cmd.execute", { id: "view3d.mode", params }).then(
        () => undefined,
        () => undefined,
      );
    for (const m of Object.keys(MODE_STYLES) as StyledMode[]) {
      if (own[m] !== UI_DEFAULTS.mode3d[m]) await send({ style: own[m], show: false });
    }
    if (!same(own, UI_DEFAULTS.mode3d)) await send({ mode: own.mode, show: false });
    if (session.store.getState().status === "ready") phase = "told";
  };
  const follow = (s: EngineState) => {
    if (s.status !== "ready") {
      phase = "waiting";
      return;
    }
    if (phase === "waiting") {
      phase = "telling";
      void start();
    }
    if (phase !== "told" || s.view3d === null || s.activeDoc === null) return;
    const { mode, style } = s.view3d;
    const was = ui.getState().mode3d;
    const next: ModePrefs = mode === "rendered" ? { ...was, mode } : { ...was, mode, [mode]: style };
    if (!same(was, next)) ui.setState({ mode3d: next });
  };
  const stop = session.store.subscribe(follow);
  follow(session.store.getState());
  return stop;
}
