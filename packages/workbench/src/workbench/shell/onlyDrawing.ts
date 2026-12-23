import type { EngineSession } from "../../engine/index.ts";
import type { UiStore } from "../../state/ui.ts";

/* "Only the drawing": everything but the drawing, the view switch and what the running command needs goes
 * out of sight, and comes back as it was. */

/** The action id of the key that switches it (Ctrl+0 unless the person chose another). */
export const ONLY_DRAWING_ACTION = "interface:onlyDrawing";

export function toggleOnlyDrawing(ui: UiStore): void {
  ui.getState().setOnlyDrawing(!ui.getState().onlyDrawing);
}

/** Escape with no command running brings the panels back. Call it before the Escape reaches the engine. */
export function leaveOnlyDrawing(session: EngineSession, ui: UiStore): void {
  if (ui.getState().onlyDrawing && session.store.getState().running === null) {
    ui.getState().setOnlyDrawing(false);
  }
}
