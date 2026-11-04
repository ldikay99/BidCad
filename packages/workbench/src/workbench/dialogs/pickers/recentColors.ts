import { type ColorValue, colorsEqual } from "@bidcad/ui-kit";
import { create } from "zustand";

/** The picker shows at most this many recent colours. */
export const MAX_RECENT_COLORS = 12;

/** The list with `color` first and no duplicate, cut to `MAX_RECENT_COLORS` (pure). Logical colours are not kept. */
export function withRecent(list: readonly ColorValue[], color: ColorValue): readonly ColorValue[] {
  if (color.kind === "bylayer" || color.kind === "byblock") return list;
  return [color, ...list.filter((c) => !colorsEqual(c, color))].slice(0, MAX_RECENT_COLORS);
}

interface RecentColorsState {
  /** Newest first. */
  colors: readonly ColorValue[];
  remember: (color: ColorValue) => void;
}

/** Colours applied from any picker during this session, shared by every picker (newest first). */
export const useRecentColors = create<RecentColorsState>()((set) => ({
  colors: [],
  remember: (color) => set((state) => ({ colors: withRecent(state.colors, color) })),
}));
