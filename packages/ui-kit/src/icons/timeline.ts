import { defineIcon } from "./core.tsx";

/*
 * Glyphs of the timeline: a key is a diamond, a moment a vertical bar, the way of the camera a dashed line.
 */

export const TimelineIcon = defineIcon("TimelineIcon", [
  ["p", "M3.75 6.75h16.5"],
  ["p", "M6.75 4.5v2.25M12 4.5v2.25M17.25 4.5v2.25"],
  ["a", "M3.75 11.25h9v3h-9z"],
  ["a", "M9.75 17.25h10.5v3H9.75z"],
]);

export const KeyAddIcon = defineIcon("KeyAddIcon", [
  ["a", "M9.75 6.750l6.75 6.75-6.75 6.750L3 13.500z"],
  ["p", "M18.75 3v6M15.75 6h6"],
]);

export const ToStartIcon = defineIcon("ToStartIcon", [
  ["w", "M5.25 5.250v13.5", 2],
  ["f", "M18.75 5.250v13.500L8.25 12z"],
]);

export const ToEndIcon = defineIcon("ToEndIcon", [
  ["w", "M18.75 5.250v13.5", 2],
  ["f", "M5.25 5.250v13.500L15.75 12z"],
]);

export const KeyPreviousIcon = defineIcon("KeyPreviousIcon", [
  ["p", "M9 6.750L3.75 12 9 17.25"],
  ["a", "M16.5 7.500L21 12l-4.5 4.500L12 12z"],
]);

export const KeyNextIcon = defineIcon("KeyNextIcon", [
  ["p", "M15 6.750L20.25 12 15 17.25"],
  ["a", "M7.5 7.500L12 12l-4.5 4.500L3 12z"],
]);

export const FrameBackIcon = defineIcon("FrameBackIcon", [
  ["w", "M17.25 6v12", 2],
  ["p", "M12.75 6.750L7.5 12l5.25 5.25"],
]);

export const FrameForwardIcon = defineIcon("FrameForwardIcon", [
  ["w", "M6.75 6v12", 2],
  ["p", "M11.25 6.750L16.5 12l-5.25 5.25"],
]);

export const CurveIcon = defineIcon("CurveIcon", [
  ["h", "M3.75 3.750v16.500h16.5"],
  ["p", "M6 18c7.5 0 5.25-12 13.5-12"],
]);

export const MagnetIcon = defineIcon("MagnetIcon", [
  ["p", "M5.25 4.500v8.250a6.75 6.75 0 0 0 13.5 0V4.500h-3.750v8.250a3 3 0 0 1-6 0V4.500z"],
  ["p", "M5.25 8.250H9M15 8.250h3.75"],
]);

export const RippleIcon = defineIcon("RippleIcon", [
  ["a", "M5.25 8.250L9 12l-3.75 3.750L1.5 12z"],
  ["h", "M13.5 8.250L17.25 12l-3.75 3.750L9.75 12z"],
  ["p", "M18 7.500L22.5 12 18 16.5"],
]);

export const FilmIcon = defineIcon("FilmIcon", [
  ["r", 3.75, 5.25, 16.5, 13.5, 1],
  [
    "p",
    "M7.5 5.250v13.500M16.5 5.250v13.500M3.75 9.750h3.750M3.75 14.250h3.750M16.5 9.750h3.750M16.5 14.250h3.75",
  ],
]);

export const CameraWayIcon = defineIcon("CameraWayIcon", [
  ["s", "M4.5 18.750c0-7.5 9-3 9-9"],
  ["d", 4.5, 18.75, 1.75],
  ["p", "M10.5 3.750h6v4.500h-6zM16.5 6l4.5-2.250v4.500z"],
]);

export const LoopPartIcon = defineIcon("LoopPartIcon", [
  ["p", "M6.75 15.750H6a3.75 3.75 0 0 1 0-7.500h12a3.75 3.75 0 0 1 0 7.500h-6.75"],
  ["p", "M13.5 13.500l-2.25 2.25 2.25 2.25"],
]);
