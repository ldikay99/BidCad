import { defineIcon } from "./core.tsx";
import { PAGE, PAGE_FOLD, PENCIL } from "./parts.ts";

/* File */

export const NewIcon = defineIcon("NewIcon", [
  ["p", PAGE],
  ["p", PAGE_FOLD],
  ["p", "M12 11.25v6M9 14.25h6"],
]);

export const OpenIcon = defineIcon("OpenIcon", [
  ["p", "M3.75 18.75V5.25h5.25l2.25 2.25h6.75v3.75"],
  ["p", "M3.75 18.75l3-7.5h14.25l-3 7.5z"],
]);

export const SaveIcon = defineIcon("SaveIcon", [
  [
    "p",
    "M3.75 5.25a1.5 1.5 0 0 1 1.5-1.5h11.25l3.75 3.75v11.25a1.5 1.5 0 0 1-1.5 1.5H5.25a1.5 1.5 0 0 1-1.5-1.5z",
  ],
  ["p", "M8.25 3.75v4.5h6.75v-4.5"],
  ["p", "M7.5 20.25v-6h9v6"],
]);

export const SaveAsIcon = defineIcon("SaveAsIcon", [
  ["p", "M3.75 5.25a1.5 1.5 0 0 1 1.5-1.5h8.25l3.75 3.75V9.75"],
  ["p", "M3.75 5.25v13.5a1.5 1.5 0 0 0 1.5 1.5h5.25"],
  ["p", "M7.5 3.75v3.75h5.25V3.75"],
  ["p", "M7.5 20.25v-5.25h3"],
  ["p", PENCIL],
]);

export const ExportIcon = defineIcon("ExportIcon", [
  ["p", "M12.75 3.75h-7.5a1.5 1.5 0 0 0-1.5 1.5v13.5a1.5 1.5 0 0 0 1.5 1.5h7.5"],
  ["p", "M9.75 12h11.25M17.25 8.25 21 12l-3.75 3.75"],
]);

export const PrintIcon = defineIcon("PrintIcon", [
  ["p", "M6.75 8.25v-4.5h10.5v4.5"],
  [
    "p",
    "M6.75 17.25h-1.5a1.5 1.5 0 0 1-1.5-1.5v-6a1.5 1.5 0 0 1 1.5-1.5h13.5a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5h-1.5",
  ],
  ["p", "M6.75 14.25h10.5v6H6.75z"],
  ["d", 17.25, 11.25, 1],
]);

export const CloseIcon = defineIcon("CloseIcon", [["p", "M6 6l12 12M18 6 6 18"]]);

/* Edit */

export const UndoIcon = defineIcon("UndoIcon", [
  ["p", "M8.25 9.75h6.75a4.5 4.5 0 0 1 0 9H9.75"],
  ["p", "M11.25 6.75l-3 3 3 3"],
]);

export const RedoIcon = defineIcon("RedoIcon", [
  ["p", "M15.75 9.75H9a4.5 4.5 0 0 0 0 9h5.25"],
  ["p", "M12.75 6.75l3 3-3 3"],
]);

export const CutIcon = defineIcon("CutIcon", [
  ["c", 7.5, 17.25, 2.25],
  ["c", 16.5, 17.25, 2.25],
  ["p", "M8.9 15.4 17.25 3.75"],
  ["p", "M15.1 15.4 6.75 3.75"],
]);

export const CopyIcon = defineIcon("CopyIcon", [
  ["r", 8.25, 8.25, 12, 12, 1.5],
  ["p", "M8.25 15.75h-3a1.5 1.5 0 0 1-1.5-1.5v-9a1.5 1.5 0 0 1 1.5-1.5h9a1.5 1.5 0 0 1 1.5 1.5v3"],
]);

export const PasteIcon = defineIcon("PasteIcon", [
  ["r", 5.25, 5.25, 13.5, 15, 1.5],
  ["r", 8.25, 3.75, 7.5, 3.75, 1.2],
  ["p", "M8.25 12h7.5M8.25 15.75h4.5"],
]);

export const EraseIcon = defineIcon("EraseIcon", [
  [
    "rot",
    45,
    12,
    12,
    [
      ["r", 7.75, 5, 8.5, 14, 1.5],
      ["p", "M7.75 14.5h8.5"],
    ],
  ],
]);

export const SelectIcon = defineIcon("SelectIcon", [
  ["p", "M6 4.5v13.5l3.75-3.75 3 6 2.25-1.125-3-5.875h5.25z"],
]);

export const SelectWindowIcon = defineIcon("SelectWindowIcon", [
  ["p", "M3.75 5.25h16.5v13.5H3.75z"],
  ["c", 9, 12, 2.25],
  ["r", 13.5, 9.75, 4.5, 4.5, 0.5],
]);

export const SelectCrossingIcon = defineIcon("SelectCrossingIcon", [
  ["s", "M3.75 5.25h12v13.5h-12z"],
  ["c", 15.75, 12, 4.5],
  ["d", 8.25, 12, 1.25],
]);

export const QuickSelectIcon = defineIcon("QuickSelectIcon", [
  ["p", "M4.5 5.25h15l-5.75 7.5v6l-3.5-1.5v-4.5z"],
  ["p", "M18.75 15v3.75M16.875 16.875h3.75"],
]);
