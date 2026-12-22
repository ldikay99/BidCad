import { type PointerEvent, type RefObject, useEffect, useRef, useState } from "react";
import type { LayerField } from "./switches.ts";

/** A drag down a column of switches, while the button or finger is down and until the engine answers. */
export interface Paint {
  field: LayerField;
  value: boolean;
  /** The row the drag started on, and the one the pointer is over. */
  origin: number;
  to: number;
}

/** How long a finger rests on a row before it selects instead of tapping (ms). */
const LONG_PRESS_MS = 450;
/** A finger that moved this far (px) is scrolling, not resting. */
const PRESS_SLOP = 8;
/** Near the top or bottom of the list a drag scrolls it (px from the edge, and px per move). */
const EDGE = 24;
const EDGE_STEP = 8;

/**
 * The two pointer gestures of the list: dragging down a column of switches sets every row passed to the
 * same state, and resting a finger on a row selects it. Both take the click that would follow them.
 */
export function useGestures(
  rowsRef: RefObject<HTMLElement | null>,
  scrollRef: RefObject<HTMLElement | null>,
  rowHeight: number,
) {
  const [paint, setPaint] = useState<Paint | null>(null);
  /** The click that ends a drag or a long press is not a click. */
  const swallow = useRef(false);
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);

  const startPaint = (
    event: PointerEvent<HTMLElement>,
    origin: number,
    count: number,
    field: LayerField,
    value: boolean,
    commit: (paint: Paint) => Promise<unknown>,
  ) => {
    // The press belongs to the switch: the row under it neither selects nor opens a shortcut menu.
    event.stopPropagation();
    swallow.current = false;
    if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey) return;
    stop.current?.();
    const { pointerId } = event;
    let to = origin;
    let moved = false;
    const move = (e: globalThis.PointerEvent) => {
      if (e.pointerId !== pointerId) return;
      const scroller = scrollRef.current;
      if (scroller !== null) {
        const box = scroller.getBoundingClientRect();
        if (e.clientY > box.bottom - EDGE) scroller.scrollTop += EDGE_STEP;
        else if (e.clientY < box.top + EDGE + rowHeight) scroller.scrollTop -= EDGE_STEP;
      }
      const top = rowsRef.current?.getBoundingClientRect().top ?? 0;
      const at = Math.min(count - 1, Math.max(0, Math.floor((e.clientY - top) / rowHeight)));
      if (at !== origin) moved = true;
      if (!moved || at === to) return;
      to = at;
      setPaint({ field, value, origin, to });
    };
    const end = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", key, true);
      stop.current = null;
    };
    const up = (e: globalThis.PointerEvent) => {
      if (e.pointerId !== pointerId) return;
      end();
      if (!moved) return;
      swallow.current = true;
      setTimeout(() => {
        swallow.current = false;
      }, 0);
      // The painted rows keep their look until the engine's table arrives: no flicker back.
      void commit({ field, value, origin, to }).finally(() => setPaint(null));
    };
    const cancel = () => {
      end();
      setPaint(null);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !moved) return;
      e.preventDefault();
      e.stopPropagation();
      swallow.current = true;
      cancel();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", key, true);
    stop.current = end;
  };

  const startPress = (event: PointerEvent<HTMLElement>, onLong: () => void) => {
    swallow.current = false;
    if (event.pointerType !== "touch" || !event.currentTarget.contains(event.target as Node)) return;
    // The workbench opens its shortcut menu on a long touch; in this list a long touch selects.
    event.stopPropagation();
    stop.current?.();
    const { pointerId, clientX, clientY } = event;
    const timer = setTimeout(() => {
      end();
      swallow.current = true;
      onLong();
    }, LONG_PRESS_MS);
    const move = (e: globalThis.PointerEvent) => {
      if (e.pointerId === pointerId && Math.hypot(e.clientX - clientX, e.clientY - clientY) > PRESS_SLOP)
        end();
    };
    const up = (e: globalThis.PointerEvent) => {
      if (e.pointerId === pointerId) end();
    };
    const end = () => {
      clearTimeout(timer);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      stop.current = null;
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
    stop.current = end;
  };

  return { paint, startPaint, startPress, swallowed: () => swallow.current };
}
