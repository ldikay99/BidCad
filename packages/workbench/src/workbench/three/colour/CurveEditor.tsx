import { type KeyboardEvent, type PointerEvent, useRef, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { CurvePoint } from "./grades.ts";

const SIZE = 100;
/** Points as near as this are the same one. */
const NEAR = 0.06;
const MOST = 16;
const STEP = 0.02;
const clamp = (v: number) => Math.min(1, Math.max(0, v));
const round = (v: number) => Math.round(clamp(v) * 1000) / 1000;

/** With the corners that the renderer adds when no point is at an end. */
function whole(points: readonly CurvePoint[]): CurvePoint[] {
  const sorted = [...points].sort((a, b) => a[0] - b[0]);
  return [
    ...(sorted[0]?.[0] === 0 ? [] : [[0, 0] as const]),
    ...sorted,
    ...(sorted.at(-1)?.[0] === 1 ? [] : [[1, 1] as const]),
  ];
}

/** The curve through the points without overshooting between them: as the renderer goes (monotone cubic). */
function pathOf(points: readonly CurvePoint[]): string {
  const p = whole(points);
  const n = p.length;
  const at = (i: number) => p[Math.min(n - 1, Math.max(0, i))] as CurvePoint;
  const slope = (i: number) => (at(i + 1)[1] - at(i)[1]) / Math.max(1e-6, at(i + 1)[0] - at(i)[0]);
  const m = p.map((_, i) => {
    if (i === 0) return slope(0);
    if (i === n - 1) return slope(n - 2);
    const [a, b] = [slope(i - 1), slope(i)];
    return a * b <= 0 ? 0 : (2 * a * b) / (a + b);
  });
  const xy = (x: number, y: number) => `${(x * SIZE).toFixed(2)} ${((1 - clamp(y)) * SIZE).toFixed(2)}`;
  let d = `M${xy(...at(0))}`;
  for (let i = 0; i + 1 < n; i++) {
    const [a, b] = [at(i), at(i + 1)];
    const h = (b[0] - a[0]) / 3;
    d += `C${xy(a[0] + h, a[1] + (m[i] ?? 0) * h)} ${xy(b[0] - h, b[1] - (m[i + 1] ?? 0) * h)} ${xy(...b)}`;
  }
  return d;
}

/**
 * The tone curve: across what the picture has, up what it becomes. A click adds a point, a drag moves it, and
 * pulled out of the field (or with Delete) it goes.
 */
export function CurveEditor({
  points,
  onTry,
  onKeep,
}: {
  points: readonly CurvePoint[];
  onTry: (points: readonly CurvePoint[]) => void;
  onKeep: (points: readonly CurvePoint[]) => void;
}) {
  const { t } = useI18n();
  const field = useRef<HTMLFieldSetElement>(null);
  const [held, setHeld] = useState<number | null>(null);
  const place = (e: PointerEvent): { x: number; y: number; out: boolean } => {
    const box = field.current?.getBoundingClientRect() ?? new DOMRect(0, 0, 1, 1);
    const [x, y] = [(e.clientX - box.left) / box.width, 1 - (e.clientY - box.top) / box.height];
    return { x: round(x), y: round(y), out: x < -0.2 || x > 1.2 || y < -0.25 || y > 1.25 };
  };
  const moved = (i: number, x: number, y: number): CurvePoint[] => {
    // It stays between its neighbours.
    const low = (points[i - 1]?.[0] ?? -NEAR) + NEAR / 3;
    const high = (points[i + 1]?.[0] ?? 1 + NEAR) - NEAR / 3;
    return points.map((p, j) => (j === i ? [round(Math.min(high, Math.max(low, x))), round(y)] : p));
  };
  const down = (e: PointerEvent<HTMLFieldSetElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const { x, y } = place(e);
    const old = points.findIndex((p) => Math.abs(p[0] - x) < NEAR && Math.abs(p[1] - y) < NEAR * 2);
    if (old >= 0) {
      setHeld(old);
      return;
    }
    if (points.length >= MOST || points.some((p) => Math.abs(p[0] - x) < NEAR / 2)) return;
    const next = [...points, [x, y] as const].sort((a, b) => a[0] - b[0]);
    setHeld(next.findIndex((p) => p[0] === x));
    onTry(next);
  };
  const move = (e: PointerEvent) => {
    if (held === null) return;
    const { x, y, out } = place(e);
    if (!out) onTry(moved(held, x, y));
  };
  const up = (e: PointerEvent) => {
    if (held === null) return;
    setHeld(null);
    onKeep(place(e).out ? points.filter((_, i) => i !== held) : points);
  };
  const key = (e: KeyboardEvent, i: number, [x, y]: CurvePoint) => {
    const by: Record<string, [number, number]> = {
      ArrowLeft: [-STEP, 0],
      ArrowRight: [STEP, 0],
      ArrowUp: [0, STEP],
      ArrowDown: [0, -STEP],
    };
    const step = by[e.key];
    if (step !== undefined) onKeep(moved(i, x + step[0], y + step[1]));
    else if (e.key === "Delete" || e.key === "Backspace") onKeep(points.filter((_, j) => j !== i));
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  const percent = (v: number) => Math.round(v * 100);
  return (
    <fieldset
      ref={field}
      aria-label={t("Tone curve")}
      onPointerDown={down}
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={() => setHeld(null)}
      className="relative m-0 h-36 w-full min-w-0 p-0 cursor-crosshair touch-none rounded-bc border border-field-border bg-field"
    >
      <svg
        viewBox={`0 0 ${SIZE} ${SIZE}`}
        preserveAspectRatio="none"
        aria-hidden="true"
        className="absolute inset-0 size-full overflow-visible"
      >
        <path
          d="M25 0V100M50 0V100M75 0V100M0 25H100M0 50H100M0 75H100M0 100 100 0"
          className="fill-none stroke-field-border"
          vectorEffect="non-scaling-stroke"
        />
        <path
          d={pathOf(points)}
          className="fill-none stroke-accent"
          strokeWidth={2}
          vectorEffect="non-scaling-stroke"
        />
      </svg>
      {points.map((p, i) => (
        <span
          // biome-ignore lint/suspicious/noArrayIndexKey: a point is its place in the order
          key={i}
          role="slider"
          tabIndex={0}
          aria-label={t("Point {n} of the curve", { n: i + 1 })}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={percent(p[1])}
          aria-valuetext={t("{from}% becomes {to}%", { from: percent(p[0]), to: percent(p[1]) })}
          onKeyDown={(e) => key(e, i, p)}
          style={{ left: `${p[0] * 100}%`, bottom: `${p[1] * 100}%` }}
          className="absolute size-3 -translate-x-1/2 translate-y-1/2 cursor-grab rounded-full border-2 border-accent bg-field"
        />
      ))}
    </fieldset>
  );
}
