import { usePortalContainer } from "@bidcad/ui-kit";
import { type RefObject, useEffect } from "react";

/** A smaller covered strip is browser chrome (an address bar), not an on-screen keyboard. */
const MIN_KEYBOARD_PX = 80;

/**
 * Publishes the height covered by the on-screen keyboard as `--bc-keyboard-inset` on the workbench root and
 * its overlay container: the docked command line and the sheets lift by it. Where the browser resizes the
 * layout itself (`interactive-widget=resizes-content`) the visual viewport stays as tall as the window and
 * the inset is 0; on iOS the visual viewport shrinks and the inset is the difference. Reads happen at most
 * once per frame and the property is written only when the value changes, so no layout work happens while
 * nothing moves.
 */
export function useKeyboardInset(rootRef: RefObject<HTMLElement | null>): void {
  const portal = usePortalContainer();
  useEffect(() => {
    const viewport = window.visualViewport;
    const root = rootRef.current;
    if (viewport === null || viewport === undefined || root === null) return;
    let frame: number | null = null;
    let applied = "0px";
    const apply = () => {
      frame = null;
      const covered = window.innerHeight - viewport.height - viewport.offsetTop;
      // A pinch-zoomed page also has a smaller visual viewport; that is not a keyboard.
      const inset = viewport.scale > 1.01 || covered < MIN_KEYBOARD_PX ? 0 : Math.round(covered);
      const value = `${inset}px`;
      if (value === applied) return;
      applied = value;
      root.style.setProperty("--bc-keyboard-inset", value);
      portal?.style.setProperty("--bc-keyboard-inset", value);
    };
    const schedule = () => {
      if (frame === null) frame = requestAnimationFrame(apply);
    };
    viewport.addEventListener("resize", schedule);
    viewport.addEventListener("scroll", schedule);
    return () => {
      viewport.removeEventListener("resize", schedule);
      viewport.removeEventListener("scroll", schedule);
      if (frame !== null) cancelAnimationFrame(frame);
      root.style.removeProperty("--bc-keyboard-inset");
      portal?.style.removeProperty("--bc-keyboard-inset");
    };
  }, [rootRef, portal]);
}
