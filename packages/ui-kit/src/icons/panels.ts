import { defineIcon } from "./core.tsx";
import { gearPath, n, polar } from "./geometry.ts";
import { LENS, LENS_HANDLE } from "./parts.ts";

/* Panels and general UI */

export const PropertiesIcon = defineIcon("PropertiesIcon", [
  ["p", "M3.75 6.75h3M11.25 6.75h9"],
  ["c", 9, 6.75, 2.25],
  ["p", "M3.75 12h9M17.25 12h3"],
  ["c", 15, 12, 2.25],
  ["p", "M3.75 17.25h1.5M9.75 17.25h10.5"],
  ["c", 7.5, 17.25, 2.25],
]);

export const LayersPanelIcon = defineIcon("LayersPanelIcon", [
  ["r", 3.75, 3.75, 16.5, 16.5, 1.5],
  ["p", "M3.75 8.25h16.5"],
  ["d", 7.5, 12, 1.25],
  ["p", "M10.5 12h6.75"],
  ["d", 7.5, 16.5, 1.25],
  ["p", "M10.5 16.5h6.75"],
]);

export const BlocksPanelIcon = defineIcon("BlocksPanelIcon", [
  ["r", 3.75, 3.75, 16.5, 16.5, 1.5],
  ["p", "M3.75 8.25h16.5"],
  ["r", 6.75, 11.25, 4.5, 4.5, 0.5],
  ["r", 12.75, 11.25, 4.5, 4.5, 0.5],
]);

export const ToolPalettesIcon = defineIcon("ToolPalettesIcon", [
  ["r", 3.75, 3.75, 16.5, 16.5, 1.5],
  ["p", "M9.75 3.75v16.5"],
  ["d", 6.75, 8.25, 1],
  ["d", 6.75, 12, 1],
  ["d", 6.75, 15.75, 1],
  ["r", 12, 7.5, 3, 3, 0.5],
  ["r", 16.5, 7.5, 3, 3, 0.5],
  ["r", 12, 13.5, 3, 3, 0.5],
  ["r", 16.5, 13.5, 3, 3, 0.5],
]);

export const QuickcalcIcon = defineIcon("QuickcalcIcon", [
  ["r", 5.25, 3.75, 13.5, 16.5, 1.5],
  ["r", 8.25, 6.75, 7.5, 3, 0.5],
  ["d", 9, 14.25, 1],
  ["d", 12, 14.25, 1],
  ["d", 15, 14.25, 1],
  ["d", 9, 17.25, 1],
  ["d", 12, 17.25, 1],
  ["d", 15, 17.25, 1],
]);

export const CommandLineIcon = defineIcon("CommandLineIcon", [
  ["r", 3.75, 5.25, 16.5, 13.5, 1.5],
  ["p", "M7.5 9.75 10.5 12l-3 2.25"],
  ["p", "M12.75 14.25h3.75"],
]);

export const SettingsIcon = defineIcon("SettingsIcon", [
  ["p", gearPath(12, 12, 8, 9, 6.6)],
  ["c", 12, 12, 2.6],
]);

export const HelpIcon = defineIcon("HelpIcon", [
  ["c", 12, 12, 8.25],
  ["p", "M9.6 9.6a2.4 2.4 0 1 1 3.6 2.07c-.8.45-1.2.95-1.2 1.83"],
  ["d", 12, 16.5, 1.1],
]);

export const SearchIcon = defineIcon("SearchIcon", [LENS, ["p", LENS_HANDLE]]);

export const PlusIcon = defineIcon("PlusIcon", [["p", "M12 5.25v13.5M5.25 12h13.5"]]);

export const MinusIcon = defineIcon("MinusIcon", [["p", "M5.25 12h13.5"]]);

export const ChevronUpIcon = defineIcon("ChevronUpIcon", [["p", "M6.75 14.25 12 9l5.25 5.25"]]);

export const ChevronDownIcon = defineIcon("ChevronDownIcon", [["p", "M6.75 9.75 12 15l5.25-5.25"]]);

export const ChevronLeftIcon = defineIcon("ChevronLeftIcon", [["p", "M14.25 6.75 9 12l5.25 5.25"]]);

export const ChevronRightIcon = defineIcon("ChevronRightIcon", [["p", "M9.75 6.75 15 12l-5.25 5.25"]]);

export const MoreIcon = defineIcon("MoreIcon", [
  ["d", 5.25, 12, 1.5],
  ["d", 12, 12, 1.5],
  ["d", 18.75, 12, 1.5],
]);

const SUN_RAYS = Array.from({ length: 8 }, (_, i) => {
  const [x0, y0] = polar(12, 12, 6.6, i * 45);
  const [x1, y1] = polar(12, 12, 8.9, i * 45);
  return `M${n(x0)} ${n(y0)}L${n(x1)} ${n(y1)}`;
}).join("");

export const SunIcon = defineIcon("SunIcon", [
  ["c", 12, 12, 3.75],
  ["p", SUN_RAYS],
]);

export const MoonIcon = defineIcon("MoonIcon", [
  ["p", "M19.48 15.49A8.25 8.25 0 1 1 8.51 4.52 7.9 7.9 0 0 0 19.48 15.49z"],
]);

export const PinIcon = defineIcon("PinIcon", [
  ["p", "M9 3.75h6l-.75 5.25 2.25 3.75h-9L9.75 9z"],
  ["p", "M12 12.75v7.5"],
]);

/* Responsive shell controls: the "Menu", "Drawings" and "Drafting aids" buttons of narrow layouts. */

export const CheckIcon = defineIcon("CheckIcon", [["p", "M5.25 12.75 9.75 17.25 18.75 6.75"]]);

export const MenuIcon = defineIcon("MenuIcon", [["p", "M3.75 6.75h16.5M3.75 12h16.5M3.75 17.25h9.75"]]);

export const DrawingsIcon = defineIcon("DrawingsIcon", [
  ["r", 3.75, 7.5, 12.75, 12.75, 1.5],
  ["p", "M7.5 7.5V5.25a1.5 1.5 0 0 1 1.5-1.5h9.75a1.5 1.5 0 0 1 1.5 1.5v10.5a1.5 1.5 0 0 1-1.5 1.5H16.5"],
  ["p", "M7.5 12.75h5.25M7.5 16.5h3"],
]);

export const DraftingAidsIcon = defineIcon("DraftingAidsIcon", [
  ["d", 6.75, 6.75],
  ["d", 12, 6.75],
  ["d", 17.25, 6.75],
  ["d", 6.75, 12],
  ["d", 17.25, 12],
  ["d", 6.75, 17.25],
  ["d", 12, 17.25],
  ["d", 17.25, 17.25],
  ["c", 12, 12, 2.25],
]);
