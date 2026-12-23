import { useStore } from "zustand";
import { useEngineSession } from "../../../engine/index.ts";
import { useUi } from "../../../state/ui.ts";
import { timelinePrefsOf } from "./prefs.ts";

/** Closing the timeline leaves its strip, as the other panels do, and the keyboard goes from one to the other. */
export function useTimelineRegion() {
  const prefs = timelinePrefsOf(useEngineSession());
  const open = useStore(prefs, (s) => s.open);
  const strip = useStore(prefs, (s) => s.strip);
  const requestFocus = useUi((s) => s.requestFocus);
  return {
    open,
    /** It is closed and says so where it was. Who never opened it has all the room for the drawing. */
    strip: strip && !open,
    toggle: () => prefs.setState({ open: !open, strip: true }),
    close: () => {
      prefs.setState({ open: false, strip: true });
      requestFocus("open:timeline");
    },
    reopen: () => {
      prefs.setState({ open: true });
      requestFocus("close:timeline");
    },
  };
}
