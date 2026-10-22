import type { ComponentType, ReactNode, SVGProps } from "react";

/*
 * BidCad icon engine. Every glyph is original artwork described as a short list of primitives on a
 * 24 x 24 grid, drawn with a 1.5 px round-capped stroke in currentColor so it follows the text tokens.
 *
 * Primitive kinds (first tuple element):
 *   p  stroked path                 f  filled path (arrow heads, solid marks)
 *   c  stroked circle (cx, cy, r)   d  filled dot (cx, cy, r = 1.25)
 *   r  stroked rect (x, y, w, h, rx = 0)
 *   a  area: stroked path with a light fill (regions, hatches)
 *   g  ghost: dashed, dimmed path   (reference geometry, the "before" state)
 *   s  dashed path at full strength (selection windows, hidden construction)
 *   h  dim: solid path at reduced strength (secondary context)
 *   w  stroked path with an explicit stroke width (lineweights)
 *   rot  [angle, cx, cy, children]  rotates a group
 *
 * Optical alignment: orthogonal strokes sit on odd multiples of 0.75 (3.75, 5.25, ... 20.25) so they land
 * on whole device pixels when the 24 grid is shown at 16 px (1.5 units = 1 px).
 */

export type Prim =
  | readonly ["p" | "f" | "a" | "g" | "s" | "h", string]
  | readonly ["w", string, number]
  | readonly ["c", number, number, number]
  | readonly ["d", number, number, number?]
  | readonly ["r", number, number, number, number, number?]
  | readonly ["rot", number, number, number, readonly Prim[]];

export interface IconProps extends Omit<SVGProps<SVGSVGElement>, "children" | "viewBox" | "title"> {
  /** Rendered size in CSS pixels (square). */
  size?: number;
  /** Accessible name. Without it the icon is decorative and hidden from assistive technology. */
  title?: string;
}

const GHOST_DASH = "1.5 3.5";
const GHOST_OPACITY = 0.6;
const DIM_OPACITY = 0.45;
const AREA_OPACITY = 0.2;

function renderPrim(prim: Prim, key: string): ReactNode {
  switch (prim[0]) {
    case "p":
      return <path key={key} d={prim[1]} />;
    case "f":
      return <path key={key} d={prim[1]} fill="currentColor" stroke="none" />;
    case "a":
      return <path key={key} d={prim[1]} fill="currentColor" fillOpacity={AREA_OPACITY} />;
    case "g":
      return <path key={key} d={prim[1]} strokeDasharray={GHOST_DASH} opacity={GHOST_OPACITY} />;
    case "s":
      return <path key={key} d={prim[1]} strokeDasharray={GHOST_DASH} />;
    case "h":
      return <path key={key} d={prim[1]} opacity={DIM_OPACITY} />;
    case "w":
      return <path key={key} d={prim[1]} strokeWidth={prim[2]} strokeLinecap="butt" />;
    case "c":
      return <circle key={key} cx={prim[1]} cy={prim[2]} r={prim[3]} />;
    case "d":
      return (
        <circle key={key} cx={prim[1]} cy={prim[2]} r={prim[3] ?? 1.25} fill="currentColor" stroke="none" />
      );
    case "r":
      return <rect key={key} x={prim[1]} y={prim[2]} width={prim[3]} height={prim[4]} rx={prim[5] ?? 0} />;
    case "rot":
      return (
        <g key={key} transform={`rotate(${prim[1]} ${prim[2]} ${prim[3]})`}>
          {prim[4].map((child, i) => renderPrim(child, `${key}.${child[0]}${i}`))}
        </g>
      );
  }
}

/** Builds a typed icon component from its primitives. Called once per glyph at module load. */
export function defineIcon(displayName: string, prims: readonly Prim[]): ComponentType<IconProps> {
  function icon({ size = 24, title, ...rest }: IconProps) {
    return (
      // biome-ignore lint/a11y/noSvgWithoutTitle: the <title> is rendered when a title prop is given; otherwise the icon is decorative and aria-hidden.
      <svg
        xmlns="http://www.w3.org/2000/svg"
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
        role={title === undefined ? "presentation" : "img"}
        aria-hidden={title === undefined ? true : undefined}
        focusable="false"
        {...rest}
      >
        {title === undefined ? null : <title>{title}</title>}
        {prims.map((prim, i) => renderPrim(prim, `${prim[0]}${i}`))}
      </svg>
    );
  }
  icon.displayName = displayName;
  return icon;
}

/** Repeats a group `count` times around a centre, `360 / count` degrees apart. */
export function spin(count: number, cx: number, cy: number, children: readonly Prim[]): readonly Prim[] {
  return Array.from({ length: count }, (_, i): Prim => ["rot", (i * 360) / count, cx, cy, children]);
}
