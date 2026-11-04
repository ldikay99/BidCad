import { useSyncExternalStore } from "react";

/**
 * Viewport width from which the tool sets keep their resizable dock and the status bar its nine toggles. The
 * design table gives both from 1440 px (XL) and an icon rail and "Drafting aids" below, but a 1280 px laptop
 * still leaves the drawing more than half of the width beside a 220 px dock and a 360 px palettes dock, and
 * desktops at 1280 and 1366 must not change.
 */
export const DESKTOP_MIN_WIDTH = 1280;

const QUERY = `(min-width: ${DESKTOP_MIN_WIDTH}px)`;

function subscribe(onChange: () => void): () => void {
  if (typeof window.matchMedia !== "function") return () => {};
  const list = window.matchMedia(QUERY);
  list.addEventListener("change", onChange);
  return () => list.removeEventListener("change", onChange);
}

const snapshot = () => typeof window.matchMedia === "function" && window.matchMedia(QUERY).matches;

/** True while the real viewport is at least `DESKTOP_MIN_WIDTH` wide; re-renders only when that flips. */
export function useDesktopWidth(): boolean {
  return useSyncExternalStore(subscribe, snapshot, () => true);
}
