import type { EngineSession } from "../../engine/index.ts";
import { pushHistory } from "../../engine/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { clickAt, placeComponent } from "./placing.ts";

/** What a palette puts in a drag. */
export const COMPONENT_DRAG = "application/x-bidcad-component";
export const MATERIAL_DRAG = "application/x-bidcad-material";

/** A material dropped on an object: a click selects what is there, which then takes the material. */
export async function assignAt(
  session: EngineSession,
  material: string,
  x: number,
  y: number,
): Promise<void> {
  if (session.store.getState().running !== null) return;
  await session.send("selection.set", { handles: [] });
  await clickAt(session, x, y);
  const handles = session.store.getState().selection;
  if (handles.length === 0) return;
  await session.runCommand("material.assign", { handles: [...handles], material });
}

/**
 * Lets components and materials be dropped onto the drawing surface around `anchor` (its parent holds the
 * canvas). Returns the function that stops.
 */
export function acceptDrops(anchor: HTMLElement, session: EngineSession): () => void {
  const surface = anchor.parentElement;
  if (surface === null) return () => undefined;
  const wanted = (e: DragEvent) =>
    e.dataTransfer?.types.includes(COMPONENT_DRAG) || e.dataTransfer?.types.includes(MATERIAL_DRAG);
  const over = (e: DragEvent) => {
    if (!wanted(e) || e.dataTransfer === null) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
  };
  const drop = (e: DragEvent) => {
    const canvas = surface.querySelector("canvas");
    if (!wanted(e) || e.dataTransfer === null || canvas === null) return;
    e.preventDefault();
    e.stopPropagation();
    const box = canvas.getBoundingClientRect();
    const [x, y] = [e.clientX - box.left, e.clientY - box.top];
    const component = e.dataTransfer.getData(COMPONENT_DRAG);
    const material = e.dataTransfer.getData(MATERIAL_DRAG);
    const done = component
      ? placeComponent(session, component, null, {}, { x, y })
      : assignAt(session, material, x, y);
    done.catch((error: unknown) => pushHistory(session.store, [{ text: errorText(error), kind: "error" }]));
  };
  surface.addEventListener("dragover", over);
  surface.addEventListener("drop", drop);
  return () => {
    surface.removeEventListener("dragover", over);
    surface.removeEventListener("drop", drop);
  };
}
