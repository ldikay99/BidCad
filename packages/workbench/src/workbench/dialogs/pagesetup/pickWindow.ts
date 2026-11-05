import type { EngineSession } from "../../../engine/index.ts";
import type { UsePick } from "../common/pick.tsx";
import { isModelSpace, MODEL_SPACE, type PlotWindow } from "./model.ts";

/**
 * Two corners picked on the drawing, in the space they belong to: a layout's window is in its paper
 * space, so the layout is shown while the person picks (and the tab that was shown comes back). `null`
 * when the person gave up. Rejects with the engine's refusal (a layout that is gone).
 */
export async function pickWindow(
  session: EngineSession,
  pick: UsePick,
  words: { first: string; opposite: string },
  space: string,
  shown: string,
): Promise<PlotWindow | null> {
  const target = isModelSpace(space) ? MODEL_SPACE : space;
  const switching = shown.toLowerCase() !== target.toLowerCase();
  try {
    if (switching) await session.runCommand("layout.set", { name: target });
    const first = (await pick.start({ mode: "point", message: words.first }))?.points[0];
    if (first === undefined) return null;
    const second = (await pick.start({ mode: "point", message: words.opposite }))?.points[0];
    if (second === undefined) return null;
    return [
      Math.min(first[0], second[0]),
      Math.min(first[1], second[1]),
      Math.max(first[0], second[0]),
      Math.max(first[1], second[1]),
    ];
  } finally {
    if (switching) await session.runCommand("layout.set", { name: shown }).catch(() => undefined);
  }
}
