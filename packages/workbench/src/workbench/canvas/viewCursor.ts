import type { Half3d, Tool3d } from "@bidcad/protocol";
import type { EngineState } from "../../engine/index.ts";
import { halfAt } from "../three/split.ts";
import { CLICK_SLOP } from "./gesture.ts";

type Cursor = "none" | "grab" | "grabbing" | "move" | "zoom-in" | "crosshair";

const REST: Readonly<Record<Tool3d, Cursor>> = {
  turn: "grab",
  slide: "move",
  zoom: "zoom-in",
  select: "none",
};

/**
 * The pointer over the canvas. The renderer draws the crosshair where a click points at something (the
 * drawing, a command's prompt, the Select tool): there the pointer is hidden. In the 3D view the pointer
 * says what dragging does. `over`: the view the pointer is in.
 */
export function canvasCursor(
  state: Pick<EngineState, "view3d" | "activeDoc" | "running">,
  over: Half3d,
  onHandle = false,
): Cursor {
  if (onHandle) return "move";
  if (over === "plan" || state.running !== null) return "none";
  if (state.view3d?.walking === true) return "grab";
  return REST[state.view3d?.tool ?? "turn"];
}

/** What the drag that starts with this button does, as its pointer; `null` when it draws a window. */
function dragCursor(state: EngineState, button: number, shift: boolean, ctrl: boolean): Cursor | null {
  if (state.view3d?.walking === true) return "grabbing";
  if (button === 2) return "move";
  if (button === 1) return shift ? "move" : ctrl ? "zoom-in" : "grabbing";
  const tool = state.view3d?.tool ?? "turn";
  const selects = state.running === null || state.prompt?.accept.select === true;
  if (selects && (shift || tool === "select")) return "crosshair";
  return tool === "slide" ? "move" : tool === "zoom" ? "zoom-in" : "grabbing";
}

/** Shows the pointer of a drag on the canvas from the moment it is one until the button comes up. */
export class DragCursor {
  readonly #canvas: HTMLElement;
  readonly #state: () => EngineState;
  readonly #onHandle: () => boolean;
  #press: { x: number; y: number; cursor: Cursor | null } | null = null;

  constructor(canvas: HTMLElement, state: () => EngineState, onHandle: () => boolean = () => false) {
    this.#canvas = canvas;
    this.#onHandle = onHandle;
    this.#state = state;
  }

  down(e: PointerEvent): void {
    const state = this.#state();
    // What the handle does has its own pointer.
    if (this.#onHandle()) return;
    if (this.#press !== null || halfAt(state, e.offsetX, e.offsetY) === "plan") return;
    const cursor = dragCursor(state, e.button, e.shiftKey, e.ctrlKey);
    this.#press = { x: e.offsetX, y: e.offsetY, cursor };
  }

  move(e: PointerEvent): void {
    const press = this.#press;
    if (press === null || press.cursor === null) return;
    if (Math.hypot(e.offsetX - press.x, e.offsetY - press.y) <= CLICK_SLOP) return;
    this.#canvas.style.cursor = press.cursor;
    press.cursor = null;
  }

  end(): void {
    this.#press = null;
    this.#canvas.style.cursor = "";
  }
}
