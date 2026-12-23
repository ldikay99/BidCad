import { type KeyboardEvent, type PointerEvent, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { Ease } from "./animation.ts";
import { easePath } from "./EaseDrawing.tsx";
import { trackDrag } from "./pointer.ts";

type Curve = readonly [number, number, number, number];

/** Where the points are drawn when the curve has none yet. */
const START: Curve = [0.33, 0.12, 0.67, 0.88];
/** How far the engine lets a curve go beyond its ends. */
const OVER = { min: -1, max: 2 } as const;
const STEP = 0.05;

const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));
const tidy = (v: number) => Math.round(v * 1000) / 1000;

function moved(c: Curve, point: 0 | 1, x: number, y: number): Curve {
  const at = [tidy(clamp(x, 0, 1)), tidy(clamp(y, OVER.min, OVER.max))] as const;
  return point === 0 ? [at[0], at[1], c[2], c[3]] : [c[0], c[1], at[0], at[1]];
}

/** A curve of time with its two points, drawn in a box of an SVG; the points are dragged, or moved by the arrows. */
export function EaseHandles({
  ease,
  box,
  onDraw,
}: {
  ease: Ease;
  box: { x: number; y: number; width: number; height: number };
  onDraw: (e: Ease, done: boolean | null) => void;
}) {
  const { t } = useI18n();
  const [draft, setDraft] = useState<Curve | null>(null);
  const shown: Ease = draft ?? ease;
  const curve: Curve = shown === null || shown === "hold" ? START : shown;
  const names = [t("Start of the curve"), t("End of the curve")] as const;

  const drag = (e: PointerEvent, point: 0 | 1) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    (e.currentTarget as SVGElement).focus({ preventScroll: true });
    const [x, y] = [curve[point * 2] as number, curve[point * 2 + 1] as number];
    let last: Curve = curve;
    trackDrag(e, {
      move: ({ dx, dy }) => {
        last = moved(curve, point, x + dx / box.width, y - dy / box.height);
        setDraft(last);
        onDraw(last, false);
      },
      end: (_, how) => {
        setDraft(null);
        if (how.moved) onDraw(last, how.cancelled ? null : true);
      },
    });
  };
  const handleKey = (e: KeyboardEvent, point: 0 | 1) => {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
    if (by === undefined) return;
    e.preventDefault();
    e.stopPropagation();
    const [dx = 0, dy = 0] = by;
    onDraw(
      moved(
        curve,
        point,
        (curve[point * 2] as number) + dx * STEP,
        (curve[point * 2 + 1] as number) + dy * STEP,
      ),
      true,
    );
  };
  const px = (x: number) => box.x + x * box.width;
  const py = (y: number) => box.y + (1 - y) * box.height;
  const points = [
    { point: 0 as const, x: px(curve[0]), y: py(curve[1]), fx: px(0), fy: py(0) },
    { point: 1 as const, x: px(curve[2]), y: py(curve[3]), fx: px(1), fy: py(1) },
  ];
  return (
    <g>
      <rect {...box} className="fill-transparent stroke-field-border" />
      <path
        d={easePath(shown, box.width, box.height)}
        transform={`translate(${box.x} ${box.y})`}
        className="fill-none stroke-accent"
        strokeWidth={2}
        strokeDasharray={shown === null ? "4 4" : undefined}
      />
      {points.map((p) => (
        <g key={p.point}>
          <path d={`M${p.fx} ${p.fy}L${p.x} ${p.y}`} className="stroke-text-dim" strokeWidth={1} />
          <circle
            cx={p.x}
            cy={p.y}
            r={5}
            role="slider"
            tabIndex={0}
            aria-label={names[p.point]}
            aria-valuenow={Math.round((curve[p.point * 2 + 1] as number) * 100)}
            aria-valuetext={t("{time} % of the time, {way} % of the way", {
              time: Math.round((curve[p.point * 2] as number) * 100),
              way: Math.round((curve[p.point * 2 + 1] as number) * 100),
            })}
            onPointerDown={(e) => drag(e, p.point)}
            onKeyDown={(e) => handleKey(e, p.point)}
            className="cursor-grab touch-none fill-accent stroke-field outline-none focus-visible:stroke-focus-ring [paint-order:stroke]"
            strokeWidth={4}
          />
        </g>
      ))}
    </g>
  );
}
