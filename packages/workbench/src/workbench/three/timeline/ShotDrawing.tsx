import { cx } from "@bidcad/ui-kit";

/** The ready-made shots, in the order they are offered. */
export const SHOT_KINDS = [
  "reveal",
  "halfOrbit",
  "slide",
  "pushIn",
  "pullOut",
  "rise",
  "crane",
  "follow",
  "still",
] as const;
export type ShotKind = (typeof SHOT_KINDS)[number];

const HOUSE = "M26 18l8-6 8 6v9H26z";
/** Seen from above. */
const PLAN = "M27 11h14v11H27z";

/** What is looked at, and the way the camera takes; the arrow is at its end. */
const MOVES: Readonly<
  Record<ShotKind, { house: string; way: string; arrow: string; from: [number, number] }>
> = {
  slide: { house: HOUSE, way: "M12 34h40", arrow: "M48 31l5 3-5 3z", from: [12, 34] },
  pushIn: { house: PLAN, way: "M34 38V28", arrow: "M31 30l3-5 3 5z", from: [34, 38] },
  pullOut: { house: PLAN, way: "M34 26v9", arrow: "M31 34l3 5 3-5z", from: [34, 26] },
  reveal: { house: HOUSE, way: "M10 32c8 5 22 4 32-1", arrow: "M40 28l5 2-4 4z", from: [10, 32] },
  halfOrbit: { house: PLAN, way: "M16 17a18 13 0 0 0 36 0", arrow: "M49 19l3-5 3 5z", from: [16, 17] },
  rise: { house: HOUSE, way: "M14 33V12", arrow: "M11 14l3-6 3 6z", from: [14, 33] },
  crane: { house: HOUSE, way: "M12 33c0-14 4-22 16-26", arrow: "M26 4l6 2-4 5z", from: [12, 33] },
  follow: { house: "M8 27h16v-9h20v9h16", way: "M10 34h28v-8h16", arrow: "M51 23l6 3-6 3z", from: [10, 34] },
  still: { house: HOUSE, way: "M34 38l-9-5M34 38l9-5", arrow: "", from: [34, 38] },
};

/** A little drawing of what a ready-made shot does. */
export function ShotDrawing({ kind, className }: { kind: ShotKind; className?: string }) {
  const m = MOVES[kind];
  return (
    <svg aria-hidden="true" viewBox="0 0 68 42" className={cx("w-full", className)}>
      <path d={m.house} className="fill-control stroke-text-faint" strokeWidth={1.2} strokeLinejoin="round" />
      <path
        d={m.way}
        className="fill-none stroke-accent"
        strokeWidth={1.8}
        strokeLinecap="round"
        strokeDasharray={kind === "still" ? "2 3" : undefined}
      />
      {m.arrow === "" ? null : <path d={m.arrow} className="fill-accent" />}
      <circle cx={m.from[0]} cy={m.from[1]} r={2.6} className="fill-accent" />
    </svg>
  );
}
