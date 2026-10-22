import type { Prim } from "./core.tsx";

/* Shared building blocks reused by several glyphs. */

/** A document page with a folded corner. */
export const PAGE = "M6.75 3.75h7.5l3 3v13.5H6.75z";
export const PAGE_FOLD = "M14.25 3.75v3h3";

/** A small pencil at the lower right, used as an "edit" badge. */
export const PENCIL = "M13.5 20.25 14.25 17.25 18.75 12.75 21 15 16.5 19.5z";

/** Magnifier lens and handle. */
export const LENS: Prim = ["c", 10.5, 10.5, 6.75];
export const LENS_HANDLE = "M15.3 15.3 20.25 20.25";

/** Isometric cube (box) outline and its inner edges, centred on x = 12. */
export const CUBE_OUTLINE = "M12 3.75 19.5 7.5v9L12 20.25 4.5 16.5v-9z";
export const CUBE_EDGES = "M4.5 7.5 12 11.25l7.5-3.75M12 11.25v9";
