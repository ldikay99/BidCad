import { useState } from "react";
import { safeStorage } from "../../../state/ui.ts";

/** How the person likes to see the layers: remembered between sessions, in BidCad's own storage key. */
export const LAYERS_VIEW_KEY = "bidcad:layers";

export interface LayersView {
  mode: "grouped" | "list";
  /** Groups opened or closed by hand; the others follow the default. */
  open: Readonly<Record<string, boolean>>;
}

const DEFAULT_VIEW: LayersView = { mode: "grouped", open: {} };

/** The most groups remembered (a drawing has a handful; this only bounds what storage can grow to). */
const MAX_REMEMBERED = 200;

/** Reads untrusted stored text: anything odd falls back to the default. */
export function parseView(text: string | null): LayersView {
  if (text === null) return DEFAULT_VIEW;
  try {
    const data = JSON.parse(text) as { mode?: unknown; open?: unknown } | null;
    if (data === null || typeof data !== "object") return DEFAULT_VIEW;
    const open: Record<string, boolean> = {};
    if (data.open !== null && typeof data.open === "object") {
      for (const [key, value] of Object.entries(data.open).slice(0, MAX_REMEMBERED)) {
        if (typeof value === "boolean") open[key] = value;
      }
    }
    return { mode: data.mode === "list" ? "list" : "grouped", open };
  } catch {
    return DEFAULT_VIEW;
  }
}

export function useLayersView() {
  const [view, setView] = useState(() => parseView(safeStorage.getItem(LAYERS_VIEW_KEY) as string | null));
  const save = (next: LayersView) => {
    setView(next);
    safeStorage.setItem(LAYERS_VIEW_KEY, JSON.stringify(next));
  };
  return {
    mode: view.mode,
    open: view.open,
    setMode: (mode: LayersView["mode"]) => save({ ...view, mode }),
    setOpen: (key: string, open: boolean) => save({ ...view, open: { ...view.open, [key]: open } }),
  };
}
