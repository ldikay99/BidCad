import { type KeyboardEvent, type PointerEvent, type ReactNode, useRef } from "react";
import { cx } from "../cx.ts";

export interface SurfaceProps {
  /** Accessible name. */
  label: string;
  /** Spoken value, for example "Saturation 40 %, brightness 60 %". */
  valueText: string;
  /** Current position, 0 to 1 from the left and from the top. */
  x: number;
  y: number;
  /** One axis (a slider along x) or two (an area). */
  axes: "x" | "xy";
  /** The value shown to assistive technology, 0 to 100. */
  now: number;
  /** The pointer moved to (x, y), both 0 to 1 from the left and from the top of the surface. */
  onMove: (x: number, y: number) => void;
  /** A key moved the value: `dx` along x, `dy` upwards (positive = more), in steps (1, or 10 with Shift). */
  onNudge: (dx: number, dy: number) => void;
  /** The interaction ended (pointer released, key released, focus left): apply the value. */
  onEnd: () => void;
  className?: string;
  children?: ReactNode;
}

const clamp01 = (n: number) => Math.min(1, Math.max(0, n));

/**
 * A draggable surface with slider semantics: the saturation and brightness area, and the hue slider. Pointer
 * and touch drag it (captured, so leaving the box keeps working), the arrow keys step it (Shift for 10), and
 * `onEnd` fires when the user lets go so the host can apply once instead of per move.
 */
export function Surface({
  label,
  valueText,
  x,
  y,
  axes,
  now,
  onMove,
  onNudge,
  onEnd,
  className,
  children,
}: SurfaceProps) {
  const rect = useRef<DOMRect | null>(null);
  const dirty = useRef(false);

  const move = (event: PointerEvent<HTMLDivElement>) => {
    const r = rect.current;
    if (r === null || r.width === 0) return;
    dirty.current = true;
    onMove(
      clamp01((event.clientX - r.left) / r.width),
      axes === "xy" ? clamp01((event.clientY - r.top) / r.height) : 0,
    );
  };

  const finish = () => {
    rect.current = null;
    if (dirty.current) {
      dirty.current = false;
      onEnd();
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 10 : 1;
    const vertical = axes === "xy";
    let dx = 0;
    let dy = 0;
    switch (event.key) {
      case "ArrowLeft":
        dx = -step;
        break;
      case "ArrowRight":
        dx = step;
        break;
      case "ArrowUp":
        if (vertical) dy = step;
        else dx = step;
        break;
      case "ArrowDown":
        if (vertical) dy = -step;
        else dx = -step;
        break;
      case "PageUp":
        if (vertical) dy = 10;
        else dx = 10;
        break;
      case "PageDown":
        if (vertical) dy = -10;
        else dx = -10;
        break;
      case "Home":
        dx = -1000;
        break;
      case "End":
        dx = 1000;
        break;
      default:
        return;
    }
    event.preventDefault();
    dirty.current = true;
    onNudge(dx, dy);
  };

  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(now)}
      aria-valuetext={valueText}
      className={cx("bc-color-surface", className)}
      data-axes={axes}
      onPointerDown={(event) => {
        if (event.pointerType === "mouse" && event.button !== 0) return;
        event.currentTarget.focus({ preventScroll: true });
        try {
          event.currentTarget.setPointerCapture(event.pointerId);
        } catch {
          // A pointer that ended already cannot be captured; the drag simply works without capture.
        }
        rect.current = event.currentTarget.getBoundingClientRect();
        move(event);
      }}
      onPointerMove={(event) => {
        if (rect.current !== null) move(event);
      }}
      onPointerUp={finish}
      onPointerCancel={finish}
      onKeyDown={onKeyDown}
      onKeyUp={finish}
      onBlur={finish}
    >
      {children}
      <span
        aria-hidden="true"
        className="bc-color-thumb"
        style={{ left: `${x * 100}%`, top: axes === "xy" ? `${y * 100}%` : "50%" }}
      />
    </div>
  );
}
