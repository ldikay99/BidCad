import type { EngineSession } from "../../engine/index.ts";
import { pushHistory } from "../../engine/store.ts";
import { type ModeName, modeSpec } from "../statusbar/modes.ts";
import { toggleMode } from "../statusbar/toggleMode.ts";

/** How the command history names each drafting mode (as the engine's toggle commands echo them). */
export const MODE_LABEL: Readonly<Record<ModeName, string>> = {
  SNAP: "Snap",
  GRID: "Grid",
  ORTHO: "Ortho",
  POLAR: "Polar",
  OSNAP: "Osnap",
  OTRACK: "Object Snap Tracking",
  DYN: "Dynamic Input",
  LWT: "Lineweight",
  QP: "Quick Properties",
};

/** The history line for a mode turned on or off (`<Ortho on>`), as the desktop convention echoes it. */
export function modeMessage(mode: ModeName, on: boolean): string {
  return `<${MODE_LABEL[mode]} ${on ? "on" : "off"}>`;
}

/**
 * A drafting mode toggled from the keyboard (F3, F7–F12): flips it through the engine, then says the new
 * state on the command line; the status bar shows it from the same settings.
 */
export async function toggleModeFromKey(session: EngineSession, mode: ModeName): Promise<void> {
  const before = session.store.getState().drafting;
  if (before === null) return;
  await toggleMode(session, mode);
  const after = session.store.getState().drafting;
  if (after === null || after === before) return;
  pushHistory(session.store, [{ text: modeMessage(mode, modeSpec(mode).isOn(after)), kind: "engine" }]);
}
