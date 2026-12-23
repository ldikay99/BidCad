import { cx } from "@bidcad/ui-kit";
import type { Ease } from "./animation.ts";

/** The line of a curve of time in a box: across is time, up is how far the camera is. */
export function easePath(ease: Ease, width: number, height: number): string {
  const p = (x: number, y: number) => `${(x * width).toFixed(2)} ${((1 - y) * height).toFixed(2)}`;
  if (ease === "hold") return `M${p(0, 0)}H${width}V0`;
  // The automatic motion depends on the way: drawn as the soft line it usually is.
  const [a, b, c, d] = ease ?? [0.33, 0.12, 0.67, 0.88];
  return `M${p(0, 0)}C${p(a, b)} ${p(c, d)} ${p(1, 1)}`;
}

/** A small picture of a curve of time. */
export function EaseDrawing({
  ease,
  size = 20,
  className,
}: {
  ease: Ease;
  size?: number;
  className?: string;
}) {
  const room = 3;
  return (
    <svg aria-hidden="true" width={size} height={size} className={cx("shrink-0 overflow-visible", className)}>
      <g transform={`translate(${room} ${room})`} fill="none" stroke="currentColor">
        <path
          d={easePath(ease, size - 2 * room, size - 2 * room)}
          strokeWidth={1.5}
          strokeDasharray={ease === null ? "2 2" : undefined}
        />
      </g>
    </svg>
  );
}
