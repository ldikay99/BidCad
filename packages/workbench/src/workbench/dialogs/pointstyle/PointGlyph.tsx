/**
 * A point style drawn as a picture: the shape of PDMODE 0 to 4 at the centre (a dot, nothing, a plus, a
 * cross, a vertical tick) with the circle (32) and square (64) around it. Pure SVG, in the text colour.
 */
export function PointGlyph({ mode, size = 28 }: { mode: number; size?: number }) {
  const shape = mode & 7;
  const circle = (mode & 32) !== 0;
  const square = (mode & 64) !== 0;
  return (
    <svg
      viewBox="-12 -12 24 24"
      width={size}
      height={size}
      aria-hidden="true"
      focusable="false"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
    >
      {shape === 0 ? <circle cx="0" cy="0" r="1.4" fill="currentColor" /> : null}
      {shape === 2 ? <path d="M-6 0H6M0 -6V6" /> : null}
      {shape === 3 ? <path d="M-5 -5L5 5M5 -5L-5 5" /> : null}
      {shape === 4 ? <path d="M0 0V-7" /> : null}
      {circle ? <circle cx="0" cy="0" r="8" /> : null}
      {square ? <rect x="-8" y="-8" width="16" height="16" /> : null}
    </svg>
  );
}
