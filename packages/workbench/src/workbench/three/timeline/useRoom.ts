import { type RefObject, useEffect, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../../engine/index.ts";
import { timelinePrefsOf } from "./prefs.ts";

/** How high the 3D view is over an open timeline, for controls that need their room; else no limit. */
export function useRoom(view: RefObject<HTMLElement | null>): number {
  const open = useStore(timelinePrefsOf(useEngineSession()), (s) => s.open);
  const [height, setHeight] = useState(Number.POSITIVE_INFINITY);
  useEffect(() => {
    const el = view.current;
    if (!open || el === null) return;
    const sizes = new ResizeObserver(() => setHeight(el.clientHeight));
    sizes.observe(el);
    return () => {
      sizes.disconnect();
      setHeight(Number.POSITIVE_INFINITY);
    };
  }, [open, view]);
  return height;
}
