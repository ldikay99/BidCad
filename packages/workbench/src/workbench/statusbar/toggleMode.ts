import type { EngineSession } from "../../engine/index.ts";
import { type ModeName, modeSpec } from "./modes.ts";

/** Flip a drafting mode through `settings.set`; the status bar shows what the engine answers. */
export async function toggleMode(session: EngineSession, mode: ModeName): Promise<void> {
  const drafting = session.store.getState().drafting;
  if (drafting === null) return;
  await session.setSettings(modeSpec(mode).toggle(drafting));
}
