import { defineIcon, type Prim } from "./core.tsx";
import { bezier, head, n, polar } from "./geometry.ts";

/* Modify */

export const MoveIcon = defineIcon("MoveIcon", [
  ["p", "M12 7.25v9.5M7.25 12h9.5"],
  ["f", head(12, 3.75, -90)],
  ["f", head(12, 20.25, 90)],
  ["f", head(3.75, 12, 180)],
  ["f", head(20.25, 12, 0)],
]);

export const CopyObjectIcon = defineIcon("CopyObjectIcon", [
  ["g", "M3.75 12.75h7.5v7.5h-7.5z"],
  ["p", "M12.75 3.75h7.5v7.5h-7.5z"],
  ["p", "M9.75 14.25 14.25 9.75"],
  ["f", head(15.75, 8.25, -45, 3, 1.7)],
]);

export const RotateIcon = defineIcon("RotateIcon", [
  ["p", "M18.75 12A6.75 6.75 0 1 1 16.34 6.83"],
  ["f", head(16.34, 6.83, 40)],
  ["d", 12, 12, 1.5],
]);

export const ScaleIcon = defineIcon("ScaleIcon", [
  ["g", "M3.75 3.75h16.5v16.5H3.75z"],
  ["p", "M3.75 12.75h7.5v7.5h-7.5z"],
  ["p", "M12.75 11.25 17.25 6.75"],
  ["f", head(18.75, 5.25, -45)],
]);

export const MirrorIcon = defineIcon("MirrorIcon", [
  ["p", "M9.75 5.25v13.5h-6z"],
  ["g", "M14.25 5.25v13.5h6z"],
  ["s", "M12 3.75v16.5"],
]);

export const StretchIcon = defineIcon("StretchIcon", [
  ["p", "M3.75 8.25H12v7.5H3.75z"],
  ["g", "M12 8.25h8.25v7.5H12"],
  ["p", "M13.5 12h2.25"],
  ["f", head(18.75, 12, 0)],
]);

export const OffsetIcon = defineIcon("OffsetIcon", [
  ["p", "M3.75 3.75A16.5 16.5 0 0 1 20.25 20.25"],
  ["p", "M3.75 10.5A9.75 9.75 0 0 1 13.5 20.25"],
  ["g", "M10.64 13.36 15.42 8.58"],
]);

export const TrimIcon = defineIcon("TrimIcon", [
  ["p", "M12 3.75v16.5"],
  ["p", "M3.75 12H12"],
  ["g", "M12 12h8.25"],
]);

export const ExtendIcon = defineIcon("ExtendIcon", [
  ["p", "M20.25 3.75v16.5"],
  ["p", "M3.75 12h9"],
  ["f", head(17.25, 12, 0)],
]);

export const FilletIcon = defineIcon("FilletIcon", [
  ["p", "M3.75 3.75V14.25A6 6 0 0 0 9.75 20.25H20.25"],
  ["g", "M3.75 14.25v6h6"],
]);

export const ChamferIcon = defineIcon("ChamferIcon", [
  ["p", "M3.75 3.75V14.25L9.75 20.25H20.25"],
  ["g", "M3.75 14.25v6h6"],
]);

export const BreakIcon = defineIcon("BreakIcon", [
  ["p", "M3.75 12h4.5M15.75 12h4.5"],
  ["p", "M9.75 8.25 7.5 15.75M16.5 8.25 14.25 15.75"],
]);

export const JoinIcon = defineIcon("JoinIcon", [
  [
    "rot",
    -45,
    12,
    12,
    [
      ["r", 3.75, 9.75, 9, 4.5, 2.25],
      ["r", 11.25, 9.75, 9, 4.5, 2.25],
    ],
  ],
]);

export const ExplodeIcon = defineIcon("ExplodeIcon", [
  ["p", "M3.75 9.75V3.75h6M14.25 3.75h6v6M20.25 14.25v6h-6M9.75 20.25h-6v-6"],
  ["d", 12, 12, 1.25],
]);

export const ArrayRectIcon = defineIcon("ArrayRectIcon", [
  ["r", 3.75, 6.75, 4.5, 4.5, 0.75],
  ["r", 9.75, 6.75, 4.5, 4.5, 0.75],
  ["r", 15.75, 6.75, 4.5, 4.5, 0.75],
  ["r", 3.75, 12.75, 4.5, 4.5, 0.75],
  ["r", 9.75, 12.75, 4.5, 4.5, 0.75],
  ["r", 15.75, 12.75, 4.5, 4.5, 0.75],
]);

const POLAR_DOTS: readonly Prim[] = Array.from({ length: 6 }, (_, i): Prim => {
  const [x, y] = polar(12, 12, 7.25, -90 + i * 60);
  return ["c", Number(n(x)), Number(n(y)), 1.9];
});

export const ArrayPolarIcon = defineIcon("ArrayPolarIcon", [...POLAR_DOTS, ["d", 12, 12, 1.25]]);

const PATH_POINTS = [0, 1 / 3, 2 / 3, 1].map((t) =>
  bezier([3.75, 15.75], [8.25, 3.75], [15.75, 20.25], [20.25, 8.25], t),
);

export const ArrayPathIcon = defineIcon("ArrayPathIcon", [
  ["g", "M3.75 15.75C8.25 3.75 15.75 20.25 20.25 8.25"],
  ...PATH_POINTS.map(([x, y]): Prim => ["r", Number(n(x - 1.9)), Number(n(y - 1.9)), 3.8, 3.8, 0.6]),
]);

export const LengthenIcon = defineIcon("LengthenIcon", [
  ["p", "M3.75 7.5h9"],
  ["g", "M12.75 7.5h7.5"],
  ["p", "M3.75 16.5h16.5"],
  ["f", head(3.75, 16.5, 180)],
  ["f", head(20.25, 16.5, 0)],
]);

export const AlignIcon = defineIcon("AlignIcon", [
  ["p", "M3.75 3.75v16.5"],
  ["p", "M3.75 6.75h12M3.75 12h7.5M3.75 17.25h15"],
]);

export const MatchpropIcon = defineIcon("MatchpropIcon", [
  ["r", 5.25, 3.75, 11.25, 5.25, 1.5],
  ["p", "M16.5 6.375h2.25v4.125H12v3"],
  ["r", 10.5, 13.5, 3, 6.75, 1],
]);

export const DraworderIcon = defineIcon("DraworderIcon", [
  ["r", 9.75, 9.75, 10.5, 10.5, 1],
  ["p", "M14.25 9.75V3.75H3.75v10.5h6"],
]);
