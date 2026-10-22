/*
 * Pure helpers used while authoring icons. Everything here returns plain numbers or SVG path strings
 * so the glyph files stay declarative. Coordinates are on the 24 x 24 icon grid.
 */

/** Rounds to two decimals and drops trailing zeros so generated paths stay short. */
export function n(value: number): string {
  return String(Math.round(value * 100) / 100);
}

/** A point at `deg` degrees (screen angle: 0 = right, 90 = down) and `radius` from a centre. */
export function polar(cx: number, cy: number, radius: number, deg: number): readonly [number, number] {
  const rad = (deg * Math.PI) / 180;
  return [cx + radius * Math.cos(rad), cy + radius * Math.sin(rad)];
}

/** A closed circle as a path (for fills that need a path rather than a <circle>). */
export function circlePath(cx: number, cy: number, r: number): string {
  return `M${n(cx - r)} ${n(cy)}a${n(r)} ${n(r)} 0 1 0 ${n(2 * r)} 0a${n(r)} ${n(r)} 0 1 0 ${n(-2 * r)} 0z`;
}

/** A filled arrow head whose tip sits at (x, y) and points toward `deg` (screen angle). */
export function head(x: number, y: number, deg: number, len = 3.5, half = 1.9): string {
  const [bx, by] = polar(x, y, len, deg + 180);
  const [lx, ly] = polar(bx, by, half, deg + 90);
  const [rx, ry] = polar(bx, by, half, deg - 90);
  return `M${n(x)} ${n(y)}L${n(lx)} ${n(ly)}L${n(rx)} ${n(ry)}z`;
}

/** An arrow head at (x1, y1) pointing away from (x0, y0). */
export function headTo(x0: number, y0: number, x1: number, y1: number, len = 3.5, half = 1.9): string {
  return head(x1, y1, (Math.atan2(y1 - y0, x1 - x0) * 180) / Math.PI, len, half);
}

/** A point on a cubic Bezier curve. */
export function bezier(
  p0: readonly [number, number],
  p1: readonly [number, number],
  p2: readonly [number, number],
  p3: readonly [number, number],
  t: number,
): readonly [number, number] {
  const u = 1 - t;
  const a = u * u * u;
  const b = 3 * u * u * t;
  const c = 3 * u * t * t;
  const d = t * t * t;
  return [a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]];
}

/** A toothed gear outline centred on (cx, cy). */
export function gearPath(cx: number, cy: number, teeth: number, outer: number, inner: number): string {
  const step = 360 / teeth;
  const parts: string[] = [];
  for (let i = 0; i < teeth; i += 1) {
    const mid = i * step;
    const pts = [
      polar(cx, cy, inner, mid - step * 0.34),
      polar(cx, cy, outer, mid - step * 0.2),
      polar(cx, cy, outer, mid + step * 0.2),
      polar(cx, cy, inner, mid + step * 0.34),
    ];
    for (const [x, y] of pts) parts.push(`${parts.length === 0 ? "M" : "L"}${n(x)} ${n(y)}`);
  }
  return `${parts.join("")}z`;
}
