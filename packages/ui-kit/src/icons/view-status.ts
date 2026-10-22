import { defineIcon } from "./core.tsx";
import { circlePath, head } from "./geometry.ts";
import { LENS, LENS_HANDLE } from "./parts.ts";

/* View */

export const PanIcon = defineIcon("PanIcon", [
  ["p", "M9.75 14.25V5.25a1.5 1.5 0 0 1 3 0V10.5"],
  ["p", "M12.75 10.5V4.5a1.5 1.5 0 0 1 3 0V10.5"],
  [
    "p",
    "M15.75 10.5V6a1.5 1.5 0 0 1 3 0v8.25c0 3.7-2.55 6-6 6-2.1 0-3.6-.9-4.8-2.4L5.1 13.9a1.5 1.5 0 0 1 2.35-1.85L9.75 14.25",
  ],
]);

export const ZoomWindowIcon = defineIcon("ZoomWindowIcon", [
  LENS,
  ["p", LENS_HANDLE],
  ["p", "M7.5 8.25h6v4.5h-6z"],
]);

export const ZoomExtentsIcon = defineIcon("ZoomExtentsIcon", [
  ["p", "M3.75 9V3.75H9M15 3.75h5.25V9M20.25 15v5.25H15M9 20.25H3.75V15"],
  ["c", 12, 12, 3],
]);

export const ZoomInIcon = defineIcon("ZoomInIcon", [
  LENS,
  ["p", LENS_HANDLE],
  ["p", "M10.5 7.5v6M7.5 10.5h6"],
]);

export const ZoomOutIcon = defineIcon("ZoomOutIcon", [LENS, ["p", LENS_HANDLE], ["p", "M7.5 10.5h6"]]);

export const ZoomPreviousIcon = defineIcon("ZoomPreviousIcon", [
  LENS,
  ["p", LENS_HANDLE],
  ["p", "M13.5 10.5H8.25M10.5 8.25 8.25 10.5l2.25 2.25"],
]);

export const OrbitIcon = defineIcon("OrbitIcon", [
  [
    "rot",
    -30,
    12,
    12,
    [
      ["p", "M3.75 12a8.25 3.75 0 1 0 16.5 0 8.25 3.75 0 1 0-16.5 0"],
      ["c", 12, 12, 3],
      ["d", 16.13, 8.75, 1.5],
    ],
  ],
]);

export const NamedViewsIcon = defineIcon("NamedViewsIcon", [
  ["r", 3.75, 5.25, 16.5, 13.5, 1.5],
  ["p", "M15.75 5.25v6l-2.25-1.5-2.25 1.5v-6"],
  ["p", "M6.75 15.75h3"],
]);

export const ViewportsIcon = defineIcon("ViewportsIcon", [
  ["r", 3.75, 3.75, 16.5, 16.5, 1.5],
  ["p", "M12 3.75v16.5M12 12h8.25"],
]);

export const RegenIcon = defineIcon("RegenIcon", [
  ["p", "M5.25 12A6.75 6.75 0 0 1 17.85 8.63"],
  ["f", head(17.85, 8.63, 60)],
  ["p", "M18.75 12A6.75 6.75 0 0 1 6.15 15.38"],
  ["f", head(6.15, 15.38, -120)],
]);

/* Status toggles */

export const GridIcon = defineIcon("GridIcon", [
  ...[6, 12, 18].flatMap((y) => [6, 12, 18].map((x) => ["d", x, y, 1.25] as const)),
]);

export const SnapIcon = defineIcon("SnapIcon", [
  ["c", 12, 12, 3.25],
  ...[
    [6, 6],
    [12, 6],
    [18, 6],
    [6, 12],
    [18, 12],
    [6, 18],
    [12, 18],
    [18, 18],
  ].map(([x, y]) => ["d", x ?? 0, y ?? 0, 1] as const),
]);

export const OrthoIcon = defineIcon("OrthoIcon", [
  ["p", "M5.25 5.25v13.5h13.5"],
  ["p", "M5.25 14.25h4.5v4.5"],
]);

export const PolarIcon = defineIcon("PolarIcon", [
  ["g", "M5.25 18.75h14.25"],
  ["g", "M5.25 18.75 17.6 11.62"],
  ["g", "M5.25 18.75V4.5"],
  ["p", "M5.25 18.75 12.38 6.41"],
  ["p", "M10.25 18.75A5 5 0 0 0 7.75 14.42"],
  ["d", 5.25, 18.75, 1.5],
]);

export const OsnapIcon = defineIcon("OsnapIcon", [
  ["p", "M5.25 4.5v8.25a6.75 6.75 0 0 0 13.5 0V4.5H15v8.25a3 3 0 0 1-6 0V4.5z"],
  ["p", "M5.25 8.25H9M15 8.25h3.75"],
]);

export const OtrackIcon = defineIcon("OtrackIcon", [
  ["g", "M3.75 12h16.5"],
  ["g", "M12 3.75v16.5"],
  ["r", 9.75, 9.75, 4.5, 4.5, 0.5],
]);

export const DyninputIcon = defineIcon("DyninputIcon", [
  ["p", "M6.75 3.75v6M3.75 6.75h6"],
  ["r", 9.75, 11.25, 10.5, 6.75, 1.5],
  ["p", "M12.75 12.75v3M15.75 14.25h2.25"],
]);

export const LineweightIcon = defineIcon("LineweightIcon", [
  ["w", "M3.75 6h16.5", 1.5],
  ["w", "M3.75 12h16.5", 3],
  ["w", "M3.75 18.75h16.5", 4.5],
]);

export const TransparencyIcon = defineIcon("TransparencyIcon", [
  ["c", 9.75, 12, 6],
  ["a", circlePath(14.25, 12, 6)],
]);

export const QuickPropertiesIcon = defineIcon("QuickPropertiesIcon", [
  ["r", 9.75, 3.75, 10.5, 9, 1.5],
  ["p", "M12.75 7.5h4.5M12.75 10.5h3"],
  ["c", 7.5, 16.5, 3.75],
]);

export const SelectionCyclingIcon = defineIcon("SelectionCyclingIcon", [
  ["p", "M3.75 8.25h9v9h-9z"],
  ["p", "M8.25 12.75h9v7.5h-9z"],
  ["p", "M12.75 3.75A6 6 0 0 1 18.75 9.75"],
  ["f", head(18.75, 10.5, 90, 3, 1.7)],
]);

export const AnnotationScaleIcon = defineIcon("AnnotationScaleIcon", [
  ["p", "M8.25 11.25 12 3.75l3.75 7.5M9.4 9h5.2"],
  ["r", 3.75, 14.25, 16.5, 5.25, 1],
  ["p", "M7.5 14.25v2.25M11.25 14.25v3M15 14.25v2.25"],
]);

/* Inquiry */

export const DistanceIcon = defineIcon("DistanceIcon", [
  [
    "rot",
    -45,
    12,
    12,
    [
      ["r", 3, 9.75, 18, 4.5, 1],
      ["p", "M6.75 9.75v2.25M10.5 9.75v3M14.25 9.75v2.25M18 9.75v3"],
    ],
  ],
]);

export const AreaIcon = defineIcon("AreaIcon", [
  ["p", "M3.75 3.75h16.5v16.5H3.75z"],
  ["p", "M12 3.75v16.5M3.75 12h16.5"],
  ["a", "M3.75 12H12v8.25H3.75z"],
]);

export const IdPointIcon = defineIcon("IdPointIcon", [
  ["c", 12, 12, 5.25],
  ["d", 12, 12, 1.5],
  ["p", "M12 3.75v3M12 17.25v3M3.75 12h3M17.25 12h3"],
]);

export const ListIcon = defineIcon("ListIcon", [
  ["p", "M9.75 6.75h10.5M9.75 12h10.5M9.75 17.25h10.5"],
  ["d", 5.25, 6.75, 1.25],
  ["d", 5.25, 12, 1.25],
  ["d", 5.25, 17.25, 1.25],
]);

export const MeasureIcon = defineIcon("MeasureIcon", [
  ["p", "M3.75 12h16.5"],
  ["p", "M3.75 8.25v7.5M9.25 9.75v4.5M14.75 9.75v4.5M20.25 8.25v7.5"],
]);
