import { defineIcon } from "./core.tsx";
import { circlePath, head, headTo } from "./geometry.ts";

/* Annotate */

export const DimLinearIcon = defineIcon("DimLinearIcon", [
  ["p", "M5.25 5.25v13.5M18.75 5.25v13.5"],
  ["p", "M5.25 14.25h13.5"],
  ["f", head(5.25, 14.25, 180, 2.8, 1.35)],
  ["f", head(18.75, 14.25, 0, 2.8, 1.35)],
  ["p", "M10.5 9.75h3"],
]);

export const DimAlignedIcon = defineIcon("DimAlignedIcon", [
  [
    "rot",
    -30,
    12,
    12,
    [
      ["p", "M6 5.25v13.5M18 5.25v13.5"],
      ["p", "M6 14.25h12"],
      ["f", head(6, 14.25, 180, 2.8, 1.35)],
      ["f", head(18, 14.25, 0, 2.8, 1.35)],
      ["p", "M10.5 9.75h3"],
    ],
  ],
]);

export const DimAngularIcon = defineIcon("DimAngularIcon", [
  ["p", "M5.25 18.75h15"],
  ["p", "M5.25 18.75 17.25 6.75"],
  ["p", "M14.25 18.75A9 9 0 0 0 11.61 12.39"],
  ["f", head(14.25, 18.75, 90, 2.8, 1.35)],
  ["f", head(11.61, 12.39, -135, 2.8, 1.35)],
]);

export const DimRadiusIcon = defineIcon("DimRadiusIcon", [
  ["c", 12, 12, 8.25],
  ["p", "M12 12 16.6 7.4"],
  ["f", head(17.83, 6.17, -45)],
  ["d", 12, 12, 1.5],
]);

export const DimDiameterIcon = defineIcon("DimDiameterIcon", [
  ["c", 12, 12, 8.25],
  ["p", "M6.17 17.83 17.83 6.17"],
  ["f", head(17.83, 6.17, -45)],
  ["f", head(6.17, 17.83, 135)],
]);

export const DimArcIcon = defineIcon("DimArcIcon", [
  ["p", "M7.5 19.5A4.5 4.5 0 0 1 16.5 19.5"],
  ["p", "M3.75 19.5A8.25 8.25 0 0 1 20.25 19.5"],
  ["f", head(3.75, 19.5, 90, 2.8, 1.35)],
  ["f", head(20.25, 19.5, 90, 2.8, 1.35)],
  ["p", "M10.5 8.25h3"],
]);

export const DimOrdinateIcon = defineIcon("DimOrdinateIcon", [
  ["d", 6.75, 18, 1.75],
  ["p", "M6.75 15.75V8.25h6"],
  ["r", 12.75, 5.25, 7.5, 6, 1],
  ["p", "M14.25 8.25h4.5"],
]);

export const DimBaselineIcon = defineIcon("DimBaselineIcon", [
  ["p", "M5.25 4.5v14.25M11.25 4.5v5.25M18.75 11.25v6"],
  ["p", "M5.25 8.25h6M5.25 15.75h13.5"],
  ["f", head(5.25, 8.25, 180, 2.8, 1.35)],
  ["f", head(11.25, 8.25, 0, 2.8, 1.35)],
  ["f", head(5.25, 15.75, 180, 2.8, 1.35)],
  ["f", head(18.75, 15.75, 0, 2.8, 1.35)],
]);

export const DimContinueIcon = defineIcon("DimContinueIcon", [
  ["p", "M3.75 6.75v10.5M12 6.75v10.5M20.25 6.75v10.5"],
  ["p", "M3.75 12h16.5"],
  ["f", head(3.75, 12, 180, 2.8, 1.35)],
  ["f", head(12, 12, 0, 2.8, 1.35)],
  ["f", head(12, 12, 180, 2.8, 1.35)],
  ["f", head(20.25, 12, 0, 2.8, 1.35)],
]);

export const LeaderIcon = defineIcon("LeaderIcon", [
  ["p", "M6.75 17.25 12.75 8.25h7.5"],
  ["f", head(5.42, 19.25, 123.7, 3, 1.45)],
  ["p", "M14.25 12h6"],
]);

export const MleaderIcon = defineIcon("MleaderIcon", [
  ["p", "M13.5 10.5 5.25 5.25M13.5 10.5l-8.25 6.75M13.5 10.5h6.75"],
  ["f", headTo(13.5, 10.5, 5.25, 5.25, 3, 1.45)],
  ["f", headTo(13.5, 10.5, 5.25, 17.25, 3, 1.45)],
  ["p", "M14.25 14.25h6"],
]);

export const ToleranceIcon = defineIcon("ToleranceIcon", [
  ["r", 3.75, 8.25, 16.5, 7.5, 1],
  ["p", "M9.75 8.25v7.5M15.75 8.25v7.5"],
  ["c", 6.75, 12, 2.25],
  ["p", "M6.75 9.75v4.5M4.5 12h4.5"],
  ["p", "M11.25 12h3M17.25 12h1.5"],
]);

export const CenterMarkIcon = defineIcon("CenterMarkIcon", [
  ["g", circlePath(12, 12, 6.75)],
  ["p", "M12 8.25v7.5M8.25 12h7.5"],
  ["p", "M12 3.75v1.5M12 18.75v1.5M3.75 12h1.5M18.75 12h1.5"],
]);
