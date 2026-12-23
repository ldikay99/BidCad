import { type KeyboardEvent, type PointerEvent, useRef } from "react";
import { cx } from "../cx.ts";

export interface SplitterProps {
  /** `vertical` is a vertical bar that resizes the width of a neighbour; `horizontal` resizes a height. */
  orientation: "vertical" | "horizontal";
  /** Current size in CSS pixels of the panel the splitter resizes. */
  value: number;
  min: number;
  max: number;
  onValueChange: (value: number) => void;
  /** Accessible name (already translated), for example "Resize tool sets". */
  label: string;
  /** Set when dragging towards the start (left / up) makes the panel larger, e.g. a right-hand dock. */
  invert?: boolean;
  /** Double click: back to the size it starts with. */
  onReset?: () => void;
  /**
   * Closes the panel: dragged well past its smallest size, or Enter. The size is left as it was before the
   * drag, so the panel opens again as it was.
   */
  onCollapse?: () => void;
  className?: string;
}

const STEP = 8;
const BIG_STEP = 32;
/** How far past the smallest size a drag goes before it closes the panel, CSS pixels. */
const COLLAPSE_PAST = 48;

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

/** A resizable-panel handle: drag with a pointer or use the arrow, Home and End keys. */
export function Splitter({
  orientation,
  value,
  min,
  max,
  onValueChange,
  label,
  invert = false,
  onReset,
  onCollapse,
  className,
}: SplitterProps) {
  const drag = useRef<{ start: number; origin: number } | null>(null);
  const vertical = orientation === "vertical";
  const sign = invert ? -1 : 1;

  function position(event: PointerEvent<HTMLElement>): number {
    return vertical ? event.clientX : event.clientY;
  }

  function handlePointerDown(event: PointerEvent<HTMLDivElement>) {
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic pointers (tests, some assistive tools) cannot be captured; dragging still works.
    }
    drag.current = { start: position(event), origin: value };
  }

  function handlePointerMove(event: PointerEvent<HTMLDivElement>) {
    const current = drag.current;
    if (current === null) return;
    const wanted = current.origin + sign * (position(event) - current.start);
    if (onCollapse !== undefined && wanted < min - COLLAPSE_PAST) {
      drag.current = null;
      onValueChange(current.origin);
      onCollapse();
      return;
    }
    onValueChange(clamp(wanted, min, max));
  }

  function handlePointerEnd() {
    drag.current = null;
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const step = event.shiftKey ? BIG_STEP : STEP;
    const grow = vertical ? "ArrowRight" : "ArrowDown";
    const shrink = vertical ? "ArrowLeft" : "ArrowUp";
    let next: number;
    if (event.key === grow) next = value + sign * step;
    else if (event.key === shrink) next = value - sign * step;
    else if (event.key === "Home") next = min;
    else if (event.key === "End") next = max;
    else if (event.key === "Enter" && onCollapse !== undefined) {
      event.preventDefault();
      // The workbench's keys must not also read this Enter as "repeat the last command".
      event.stopPropagation();
      onCollapse();
      return;
    } else return;
    event.preventDefault();
    onValueChange(clamp(next, min, max));
  }

  return (
    // biome-ignore lint/a11y/useSemanticElements: a focusable window splitter has no native element.
    <div
      role="separator"
      aria-orientation={orientation}
      aria-label={label}
      aria-valuenow={Math.round(value)}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerEnd}
      onPointerCancel={handlePointerEnd}
      onDoubleClick={onReset}
      onKeyDown={handleKeyDown}
      className={cx(
        "bc-splitter shrink-0 touch-none bg-panel-border hover:bg-accent focus-visible:bg-accent",
        vertical ? "w-1 cursor-col-resize" : "h-1 cursor-row-resize",
        className,
      )}
    />
  );
}
