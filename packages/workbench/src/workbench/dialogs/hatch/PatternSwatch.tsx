import { type PatternEntry, swatchLines, swatchSize } from "./model.ts";

/** Side of a swatch in CSS pixels. */
const SIDE = 28;

/**
 * A small picture of a hatch pattern, drawn from the line families the engine defines it with (the
 * solid pattern is a filled square). A pattern without a known definition shows a plain outline.
 */
export function PatternSwatch({ pattern }: { pattern: PatternEntry }) {
  const families = pattern.lines;
  if (pattern.name === "SOLID") {
    return (
      <svg width={SIDE} height={SIDE} viewBox="0 0 28 28" aria-hidden="true" focusable="false">
        <rect x="2" y="2" width="24" height="24" fill="currentColor" />
      </svg>
    );
  }
  if (families === undefined || families.length === 0) {
    return (
      <svg width={SIDE} height={SIDE} viewBox="0 0 28 28" aria-hidden="true" focusable="false">
        <rect
          x="2.5"
          y="2.5"
          width="23"
          height="23"
          fill="none"
          stroke="currentColor"
          strokeDasharray="3 2"
          opacity="0.6"
        />
        {/* No definition to draw yet: the start of the name tells the tiles apart. */}
        <text x="14" y="17" fontSize="7" textAnchor="middle" fill="currentColor">
          {pattern.name.slice(0, 5)}
        </text>
      </svg>
    );
  }
  const size = swatchSize(families);
  const lines = swatchLines(families, size);
  return (
    <svg width={SIDE} height={SIDE} viewBox={`0 0 ${size} ${size}`} aria-hidden="true" focusable="false">
      <g transform={`matrix(1 0 0 -1 0 ${size})`} stroke="currentColor" fill="none">
        {lines.map((l, i) => (
          <line
            // The lines are regenerated together and never reordered.
            // biome-ignore lint/suspicious/noArrayIndexKey: derived, static list
            key={i}
            x1={l.x1}
            y1={l.y1}
            x2={l.x2}
            y2={l.y2}
            vectorEffect="non-scaling-stroke"
            strokeWidth={1}
            strokeLinecap="round"
            {...(l.dashes.length > 0 ? { strokeDasharray: dashArray(l.dashes, size / SIDE) } : {})}
          />
        ))}
      </g>
    </svg>
  );
}

/** A dash list as an SVG dash array in swatch pixels (dashes are in pattern units; gaps are negative). */
export function dashArray(dashes: readonly number[], unitsPerPixel: number): string {
  const lengths = dashes.map((d) => Math.max(Math.abs(d) / unitsPerPixel, 0.0001));
  // The dash array of SVG starts with a dash: a pattern that starts with a gap gets a zero dash first.
  const list = (dashes[0] ?? 1) < 0 ? [0.0001, ...lengths] : lengths;
  return (list.length % 2 === 1 ? [...list, ...list] : list).map((n) => n.toFixed(3)).join(" ");
}
