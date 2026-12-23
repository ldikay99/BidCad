/* How much of the view a palette over the 3D view takes: never its middle, and on a laptop with both docks
 * open at least 60 % of the view stays free. The toolbar moves aside by the same measure. Whole class names,
 * so that the stylesheet has them. */

/** The palettes of renders, tours and building from the plan. */
export const PANEL_WIDE = "sm:w-[min(26rem,max(16rem,38%),calc(100%-1rem))]";
/** The palettes of components and materials. */
export const PANEL_NARROW = "sm:w-[min(20rem,max(15rem,32%),calc(100%-1rem))]";
export const ASIDE_WIDE = "lg:ps-[calc(min(26rem,max(16rem,38%))+1rem)]";
export const ASIDE_NARROW = "lg:ps-[calc(min(20rem,max(15rem,32%))+1rem)]";
