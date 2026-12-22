import type { ShapeId, Size } from "./renderFormats.ts";

const BOX = { width: 28, height: 20 };
const CORNER = 4;

/**
 * A small drawing of a shape in its true proportion: paper with a folded corner, the view as a screen on
 * its foot, an own size dashed.
 */
export function ShapeDrawing({ shape, proportion }: { shape: ShapeId; proportion: Size }) {
  const ratio = Math.min(3, Math.max(1 / 3, proportion.width / proportion.height));
  const width = ratio >= BOX.width / BOX.height ? BOX.width : BOX.height * ratio;
  const height = width / ratio;
  const x = (BOX.width - width) / 2 + 1;
  const y = (BOX.height - height) / 2 + 1;
  const paper = shape === "a4" || shape === "a3" || shape === "letter";
  return (
    <svg
      aria-hidden="true"
      focusable="false"
      width={BOX.width + 2}
      height={BOX.height + 2}
      viewBox={`0 0 ${BOX.width + 2} ${BOX.height + 2}`}
      className="shrink-0 fill-none stroke-current"
      strokeWidth="1.5"
      strokeLinejoin="round"
    >
      {paper ? (
        <>
          <path d={`M${x} ${y}h${width - CORNER}l${CORNER} ${CORNER}v${height - CORNER}h${-width}z`} />
          <path d={`M${x + width - CORNER} ${y}v${CORNER}h${CORNER}`} />
        </>
      ) : (
        <rect
          x={x}
          y={y}
          width={width}
          height={height}
          rx="1.5"
          strokeDasharray={shape === "custom" ? "3 2.5" : undefined}
        />
      )}
      {shape === "screen" ? <path d={`M${x + width / 2 - 4} ${y + height - 3.5}h8`} /> : null}
    </svg>
  );
}
