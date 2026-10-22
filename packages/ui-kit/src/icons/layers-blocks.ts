import { defineIcon, type Prim, spin } from "./core.tsx";
import { head } from "./geometry.ts";
import { PENCIL } from "./parts.ts";

/* Layers */

const STACK_TOP = "M12 3.75 20.25 8.25 12 12.75 3.75 8.25z";
const STACK_MID = "M3.75 12 12 16.5l8.25-4.5";
const STACK_LOW = "M3.75 15.75 12 20.25l8.25-4.5";

export const LayersIcon = defineIcon("LayersIcon", [
  ["p", STACK_TOP],
  ["p", STACK_MID],
  ["p", STACK_LOW],
]);

const BULB = "M12 3.75a5.25 5.25 0 0 0-3 9.57v2.43h6v-2.43A5.25 5.25 0 0 0 12 3.75z";

export const LayerOnIcon = defineIcon("LayerOnIcon", [
  ["p", BULB],
  ["p", "M9.75 18.75h4.5"],
  ["p", "M10.5 9.75 12 11.25l1.5-1.5"],
  ["p", "M3.75 9h1.5M18.75 9h1.5"],
]);

export const LayerOffIcon = defineIcon("LayerOffIcon", [
  ["h", BULB],
  ["p", "M9.75 18.75h4.5"],
]);

const SNOW_ARM: readonly Prim[] = [
  ["p", "M12 12V3.75"],
  ["p", "M9.75 6.75 12 9l2.25-2.25"],
];

export const FreezeIcon = defineIcon("FreezeIcon", [...spin(6, 12, 12, SNOW_ARM)]);

export const ThawIcon = defineIcon("ThawIcon", [
  ...[0, 60, 120].map((deg): Prim => ["rot", deg, 9, 9, [["p", "M9 3.75v10.5"]]]),
  ["p", "M17.25 12.75c2 2.4 3 3.9 3 5.25a3 3 0 0 1-6 0c0-1.35 1-2.85 3-5.25z"],
]);

export const LockIcon = defineIcon("LockIcon", [
  ["r", 5.25, 11.25, 13.5, 9, 1.5],
  ["p", "M8.25 11.25V8.25a3.75 3.75 0 0 1 7.5 0v3"],
  ["d", 12, 15.75, 1.25],
  ["p", "M12 15.75v2.25"],
]);

export const UnlockIcon = defineIcon("UnlockIcon", [
  ["r", 5.25, 11.25, 13.5, 9, 1.5],
  ["p", "M8.25 11.25V8.25a3.75 3.75 0 0 1 7.5 0V9"],
  ["d", 12, 15.75, 1.25],
  ["p", "M12 15.75v2.25"],
]);

export const IsolateIcon = defineIcon("IsolateIcon", [
  ["a", STACK_TOP],
  ["h", STACK_MID],
  ["h", STACK_LOW],
]);

export const MakeCurrentIcon = defineIcon("MakeCurrentIcon", [
  ["p", "M9.75 3.75 15.75 7.5 9.75 11.25 3.75 7.5z"],
  ["p", "M3.75 11.25 9.75 15l6-3.75"],
  ["p", "M12.75 17.25 15 19.5l4.5-5.25"],
]);

export const LayerPreviousIcon = defineIcon("LayerPreviousIcon", [
  ["p", "M14.25 3.75 20.25 7.5 14.25 11.25 8.25 7.5z"],
  ["p", "M8.25 11.25 14.25 15l6-3.75"],
  ["p", "M19.5 18.75H5.25M7.5 16.5l-2.25 2.25 2.25 2.25"],
]);

/* Blocks */

export const BlockCreateIcon = defineIcon("BlockCreateIcon", [
  ["p", "M9.75 3.75 15.75 6.75v7.5l-6 3-6-3v-7.5z"],
  ["p", "M3.75 6.75 9.75 9.75l6-3M9.75 9.75v7.5"],
  ["p", "M18 15v6M15 18h6"],
]);

export const InsertIcon = defineIcon("InsertIcon", [
  ["p", "M12 10.5 18.75 13.5v4.5L12 21 5.25 18v-4.5z"],
  ["p", "M5.25 13.5 12 16.5l6.75-3M12 16.5V21"],
  ["p", "M12 3.75V8"],
  ["f", head(12, 10.5, 90)],
]);

export const BlockEditorIcon = defineIcon("BlockEditorIcon", [
  ["p", "M9 3.75 14.25 6.75v6L9 15.75 3.75 12.75v-6z"],
  ["p", "M3.75 6.75 9 9.75l5.25-3M9 9.75v6"],
  ["p", PENCIL],
]);

export const AttributeIcon = defineIcon("AttributeIcon", [
  ["p", "M12 3.75h8.25V12L12 20.25 3.75 12z"],
  ["d", 16.25, 7.75, 1.25],
]);

export const XrefIcon = defineIcon("XrefIcon", [
  ["p", "M11.25 5.25H6.75a1.5 1.5 0 0 0-1.5 1.5v10.5a1.5 1.5 0 0 0 1.5 1.5h10.5a1.5 1.5 0 0 0 1.5-1.5v-4.5"],
  ["p", "M12.75 11.25 20.25 3.75M14.25 3.75h6v6"],
]);
