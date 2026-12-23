import type { PointerEvent } from "react";

/* One drag of the pointer, told once per frame wherever it goes; Escape gives it up. */

export interface DragStep {
  /** From where it began, CSS pixels. */
  dx: number;
  dy: number;
  /** Where it is in the window. */
  x: number;
  y: number;
  shift: boolean;
  /** Ctrl, or Command. */
  ctrl: boolean;
  alt: boolean;
}

export interface DragHandlers {
  /** Every frame while it moves, once it went past the slop of a click. */
  move: (step: DragStep) => void;
  /** It ended: `moved` when it was a drag, `cancelled` when it was given up. */
  end: (step: DragStep, how: { moved: boolean; cancelled: boolean }) => void;
  /** Tell every frame, moved or not (to go on scrolling at an edge). */
  always?: boolean;
}

const SLOP = { mouse: 3, touch: 8 } as const;

export function trackDrag(event: PointerEvent, handlers: DragHandlers): void {
  const { pointerId, clientX, clientY, pointerType } = event;
  const slop = pointerType === "touch" ? SLOP.touch : SLOP.mouse;
  let moved = false;
  let frame: number | null = null;
  let step: DragStep = {
    dx: 0,
    dy: 0,
    x: clientX,
    y: clientY,
    shift: event.shiftKey,
    ctrl: event.ctrlKey || event.metaKey,
    alt: event.altKey,
  };
  const tell = () => {
    frame = null;
    handlers.move(step);
    if (handlers.always) schedule();
  };
  const schedule = () => {
    if (frame === null) frame = requestAnimationFrame(tell);
  };
  const keys = (e: KeyboardEvent | globalThis.PointerEvent) => {
    step = { ...step, shift: e.shiftKey, ctrl: e.ctrlKey || e.metaKey, alt: e.altKey };
  };
  const onMove = (e: globalThis.PointerEvent) => {
    if (e.pointerId !== pointerId) return;
    step = { ...step, dx: e.clientX - clientX, dy: e.clientY - clientY, x: e.clientX, y: e.clientY };
    keys(e);
    if (!moved && Math.hypot(step.dx, step.dy) < slop) return;
    moved = true;
    schedule();
  };
  const finish = (cancelled: boolean) => {
    if (frame !== null) cancelAnimationFrame(frame);
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("keyup", onKey, true);
    // The last place counts, whether or not a frame came after it.
    if (moved && !cancelled) handlers.move(step);
    handlers.end(step, { moved, cancelled });
  };
  const onUp = (e: globalThis.PointerEvent) => {
    if (e.pointerId === pointerId) finish(false);
  };
  const onCancel = (e: globalThis.PointerEvent) => {
    if (e.pointerId === pointerId) finish(true);
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.type === "keydown" && e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      finish(true);
      return;
    }
    keys(e);
    if (moved && ["Shift", "Control", "Meta", "Alt"].includes(e.key)) schedule();
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("keyup", onKey, true);
}
