/**
 * Which columns the palette has room for. Name, the three state switches, colour and plot always show; the
 * linetype and then the lineweight join when the palette is wide enough to show them whole. A finger needs
 * bigger switches, so on a touch screen the two text columns leave the room to them.
 */
export type LayerColumns = "full" | "linetype" | "compact" | "touch";

/** The grid every row and the header share, per column set (marker, name, on, freeze, lock, colour, ..., plot). */
export const GRID_COLUMNS: Readonly<Record<LayerColumns, string>> = {
  full: "grid-cols-[16px_minmax(72px,1fr)_20px_20px_20px_22px_76px_64px_20px]",
  linetype: "grid-cols-[16px_minmax(72px,1fr)_20px_20px_20px_22px_76px_20px]",
  compact: "grid-cols-[16px_minmax(72px,1fr)_20px_20px_20px_22px_20px]",
  touch: "grid-cols-[24px_minmax(72px,1fr)_32px_32px_32px_28px_32px]",
};
/** The palette is at least this wide (CSS px) to show the linetype column, and the lineweight one. */
export const LINETYPE_WIDTH = 266;
export const FULL_WIDTH = 330;

/** Row height with a mouse, and with a finger. */
export const ROW_HEIGHT = 24;
export const TOUCH_ROW_HEIGHT = 36;

/** The column set that fits a palette `width` CSS px wide. */
export function columnsFor(width: number, coarse = false): LayerColumns {
  if (coarse) return "touch";
  if (width >= FULL_WIDTH) return "full";
  return width >= LINETYPE_WIDTH ? "linetype" : "compact";
}
