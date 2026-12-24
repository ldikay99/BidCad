import type { EngineSession } from "../../engine/index.ts";
import { modifiersOf } from "../canvas/forwarder.ts";
import { CLICK_SLOP } from "../canvas/gesture.ts";
import { view3dRequest } from "./actions.ts";
import { modelMiddle } from "./walkView.ts";

/**
 * Looking around with the mouse without a button: the browser holds the pointer and says how it moves. A
 * click goes where the middle of the picture points. Esc lets the pointer go (the browser sees to it).
 * Returns the function that ends it; `onEnd` hears when it is over.
 */
export function lookWithMouse(session: EngineSession, canvas: HTMLElement, onEnd: () => void): () => void {
  let by: [number, number] = [0, 0];
  let frame: number | null = null;
  let pressed = 0;
  const mine = () => document.pointerLockElement === canvas;
  const point = (kind: "move" | "down" | "up", e: MouseEvent) => {
    const at = modelMiddle(session, canvas);
    void session.input("input.pointer", {
      kind,
      ...at,
      button: kind === "move" ? -1 : 0,
      buttons: kind === "down" ? 1 : 0,
      modifiers: modifiersOf(e),
      time: e.timeStamp,
      pointer: "mouse",
    });
  };
  const move = (e: MouseEvent) => {
    if (!mine()) return;
    e.stopPropagation();
    by = [by[0] + e.movementX, by[1] + e.movementY];
    if (frame !== null) return;
    frame = requestAnimationFrame(() => {
      frame = null;
      const mouse = by;
      by = [0, 0];
      pressed += Math.hypot(...mouse);
      void view3dRequest(session, "view3d.steer", { mouse });
      point("move", e);
    });
  };
  const button = (e: MouseEvent) => {
    if (!mine()) return;
    e.stopPropagation();
    e.preventDefault();
    if (e.button !== 0) return;
    if (e.type === "pointerdown") pressed = 0;
    else if (pressed <= CLICK_SLOP * 3) {
      point("down", e);
      point("up", e);
    }
  };
  const hold = (e: Event) => {
    if (mine()) e.stopPropagation();
  };
  const changed = () => {
    if (!mine()) end();
  };
  const end = () => {
    if (frame !== null) cancelAnimationFrame(frame);
    for (const [name, run] of listeners) window.removeEventListener(name, run as EventListener, true);
    document.removeEventListener("pointerlockchange", changed);
    document.removeEventListener("pointerlockerror", end);
    if (mine()) document.exitPointerLock();
    onEnd();
  };
  const listeners = [
    ["pointermove", move],
    ["pointerdown", button],
    ["pointerup", button],
    ["mousedown", hold],
    ["mouseup", hold],
    ["click", hold],
    ["dblclick", hold],
    ["contextmenu", hold],
  ] as const;
  for (const [name, run] of listeners) window.addEventListener(name, run as EventListener, true);
  document.addEventListener("pointerlockchange", changed);
  document.addEventListener("pointerlockerror", end);
  try {
    // Older browsers answer nothing.
    void Promise.resolve(canvas.requestPointerLock()).catch(end);
  } catch {
    end();
  }
  return end;
}
