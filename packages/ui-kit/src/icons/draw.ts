import { defineIcon } from "./core.tsx";
import { head } from "./geometry.ts";

/* Draw */

export const LineIcon = defineIcon("LineIcon", [
  ["p", "M5.25 18.75 18.75 5.25"],
  ["d", 5.25, 18.75, 1.75],
  ["d", 18.75, 5.25, 1.75],
]);

export const PolylineIcon = defineIcon("PolylineIcon", [
  ["p", "M3.75 17.25 8.25 8.25l5.25 6.75 6.75-9"],
  ["d", 3.75, 17.25, 1.75],
  ["d", 20.25, 6, 1.75],
]);

export const CircleIcon = defineIcon("CircleIcon", [
  ["c", 12, 12, 8.25],
  ["d", 12, 12, 1.25],
]);

export const ArcIcon = defineIcon("ArcIcon", [
  ["p", "M4.5 17.25A9 9 0 0 1 19.5 17.25"],
  ["d", 4.5, 17.25, 1.75],
  ["d", 19.5, 17.25, 1.75],
]);

export const EllipseIcon = defineIcon("EllipseIcon", [
  ["rot", -30, 12, 12, [["p", "M3.75 12a8.25 5.25 0 1 0 16.5 0 8.25 5.25 0 1 0-16.5 0"]]],
]);

export const RectangleIcon = defineIcon("RectangleIcon", [
  ["p", "M3.75 6.75h16.5v10.5H3.75z"],
  ["d", 3.75, 17.25, 1.75],
  ["d", 20.25, 6.75, 1.75],
]);

export const PolygonIcon = defineIcon("PolygonIcon", [["p", "M19.8 12l-3.9 6.75h-7.8L4.2 12l3.9-6.75h7.8z"]]);

export const SplineIcon = defineIcon("SplineIcon", [
  ["p", "M3.75 15.75C6.75 6 11.25 6 12 12C12.75 18 17.25 18 20.25 8.25"],
  ["d", 3.75, 15.75, 1.75],
  ["d", 20.25, 8.25, 1.75],
]);

export const PointIcon = defineIcon("PointIcon", [
  ["p", "M7.5 7.5l9 9M16.5 7.5l-9 9"],
  ["d", 12, 12, 2],
]);

export const XlineIcon = defineIcon("XlineIcon", [
  ["p", "M5.25 18.75 18.75 5.25"],
  ["f", head(20.25, 3.75, -45)],
  ["f", head(3.75, 20.25, 135)],
  ["d", 12, 12, 1.75],
]);

export const RayIcon = defineIcon("RayIcon", [
  ["p", "M6.75 17.25 18.75 5.25"],
  ["d", 6.75, 17.25, 1.75],
  ["f", head(20.25, 3.75, -45)],
]);

export const DonutIcon = defineIcon("DonutIcon", [
  ["c", 12, 12, 8.25],
  ["c", 12, 12, 3.75],
]);

export const HatchIcon = defineIcon("HatchIcon", [
  ["p", "M3.75 3.75h16.5v16.5H3.75z"],
  ["p", "M3.75 12 12 3.75M3.75 20.25 20.25 3.75M12 20.25l8.25-8.25"],
]);

export const GradientIcon = defineIcon("GradientIcon", [
  ["p", "M3.75 3.75h16.5v16.5H3.75z"],
  ["p", "M6.75 3.75v16.5M9.75 3.75v16.5"],
  ["h", "M12.75 3.75v16.5M15.75 3.75v16.5"],
]);

export const RegionIcon = defineIcon("RegionIcon", [
  ["a", "M4.5 16.5 6.75 6.75l10.5-2.25 2.25 9.75-8.25 5.25z"],
]);

export const BoundaryIcon = defineIcon("BoundaryIcon", [
  ["p", "M5.25 15.75 4.5 8.25 11.25 4.5l8.25 3.75-.75 9-7.5 3z"],
  ["d", 12, 12, 1.5],
]);

export const TextIcon = defineIcon("TextIcon", [["p", "M6 19.5 12 4.5l6 15M8.1 14.25h7.8"]]);

export const MtextIcon = defineIcon("MtextIcon", [
  ["p", "M3.75 16.5 7.5 6.75l3.75 9.75M4.9 13.5h5.2"],
  ["p", "M14.25 6.75h6M14.25 11.25h6M14.25 15.75h6M3.75 20.25h16.5"],
]);

export const TableIcon = defineIcon("TableIcon", [
  ["r", 3.75, 5.25, 16.5, 13.5, 1.5],
  ["p", "M3.75 9.75h16.5M3.75 14.25h16.5M9.25 9.75v9M14.75 9.75v9"],
]);

export const RevcloudIcon = defineIcon("RevcloudIcon", [
  [
    "p",
    "M5 6A2.9 2.9 0 0 1 9.67 6A2.9 2.9 0 0 1 14.33 6A2.9 2.9 0 0 1 19 6A3.4 3.4 0 0 1 19 12A3.4 3.4 0 0 1 19 18A2.9 2.9 0 0 1 14.33 18A2.9 2.9 0 0 1 9.67 18A2.9 2.9 0 0 1 5 18A3.4 3.4 0 0 1 5 12A3.4 3.4 0 0 1 5 6z",
  ],
]);

export const WipeoutIcon = defineIcon("WipeoutIcon", [
  ["a", "M8.25 5.25 15.75 6.75 14.25 18.75 6.75 17.25z"],
  ["p", "M3.75 12h2.25M16.5 12h3.75"],
]);
