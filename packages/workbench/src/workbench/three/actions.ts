import type { ExtCallArgs, ExtParamsOf } from "@bidcad/engine-client";
import type { ExtMethod } from "@bidcad/protocol";
import { type EngineSession, type EngineState, pushHistory } from "../../engine/index.ts";

/** The 3D view of the drawing shown is on. */
export function is3d(state: Pick<EngineState, "view3d" | "activeDoc">): boolean {
  return state.activeDoc !== null && state.view3d?.on === true;
}

/** Turns the 3D view on or off (the `view3d` command). */
export function show3d(session: EngineSession, on: boolean): Promise<void> {
  return session.executeCommand("view3d", { on });
}

/**
 * One `view3d.*` request. The engine's refusal goes to the command history, as a refused command does;
 * resolves `false` when it did not happen.
 */
export async function view3dRequest<M extends ExtMethod>(
  session: EngineSession,
  method: M,
  params: ExtParamsOf<M>,
): Promise<boolean> {
  const engine = session.engine;
  if (engine === null) return false;
  try {
    await engine.ext(method, ...([params] as unknown as ExtCallArgs<M>));
    return true;
  } catch (e) {
    pushHistory(session.store, [{ text: e instanceof Error ? e.message : String(e), kind: "error" }]);
    return false;
  }
}
