import { type RefObject, useEffect, useLayoutEffect } from "react";

/*
 * Collision-aware placement for the own overlays (Tooltip, Combobox, ...). R-41: whatever floats stays
 * inside the visible viewport. The maths is a pure function (`computePlacement`, unit tested); the hook
 * measures once, writes the result straight to the element (no React state, so opening costs no extra
 * render) and re-measures when the page scrolls or resizes.
 */

export type Side = "top" | "right" | "bottom" | "left";
export type Align = "start" | "center" | "end";

export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface PlacementInput {
  /** The element the floating box points at, in viewport coordinates. */
  anchor: Rect;
  /** The natural size of the floating box. */
  size: { width: number; height: number };
  /** The visible area in the same coordinates (`visualViewport` where available). */
  viewport: Rect;
  /** Preferred side; flips to the opposite side when it does not fit and the other has more room. */
  side: Side;
  align: Align;
  /** Gap between the anchor and the box. */
  offset: number;
  /** Minimum distance kept from the viewport edge. */
  padding: number;
}

export interface Placement {
  x: number;
  y: number;
  /** The side actually used (differs from the preferred one after a flip). */
  side: Side;
  /** Room left for the box along the main axis; the box scrolls inside it when taller or wider. */
  maxWidth: number;
  maxHeight: number;
}

const OPPOSITE: Record<Side, Side> = { top: "bottom", bottom: "top", left: "right", right: "left" };

function finite(value: number, fallback: number): number {
  return Number.isFinite(value) ? value : fallback;
}

function clamp(value: number, min: number, max: number): number {
  // When the box is larger than the room, the start edge wins: the beginning stays reachable.
  return Math.max(min, Math.min(value, max));
}

/** Room outside the anchor on one side, after the gap and the viewport padding. */
function room(side: Side, anchor: Rect, viewport: Rect, offset: number, padding: number): number {
  switch (side) {
    case "top":
      return anchor.top - viewport.top - offset - padding;
    case "bottom":
      return viewport.top + viewport.height - (anchor.top + anchor.height) - offset - padding;
    case "left":
      return anchor.left - viewport.left - offset - padding;
    case "right":
      return viewport.left + viewport.width - (anchor.left + anchor.width) - offset - padding;
  }
}

/** Where to put a floating box so it points at the anchor and never leaves the viewport. */
export function computePlacement(input: PlacementInput): Placement {
  const { anchor, viewport, align } = input;
  const offset = Math.max(0, finite(input.offset, 0));
  const padding = Math.max(0, finite(input.padding, 0));
  const width = Math.max(0, finite(input.size.width, 0));
  const height = Math.max(0, finite(input.size.height, 0));
  const vertical = (side: Side) => side === "top" || side === "bottom";

  let side = input.side;
  const need = (s: Side) => (vertical(s) ? height : width);
  const wanted = room(side, anchor, viewport, offset, padding);
  if (wanted < need(side)) {
    const other = OPPOSITE[side];
    const otherRoom = room(other, anchor, viewport, offset, padding);
    if (otherRoom >= need(other) || otherRoom > wanted) side = other;
  }

  const minX = viewport.left + padding;
  const minY = viewport.top + padding;
  const maxX = viewport.left + viewport.width - padding - width;
  const maxY = viewport.top + viewport.height - padding - height;

  let x: number;
  let y: number;
  if (vertical(side)) {
    y = side === "top" ? anchor.top - offset - height : anchor.top + anchor.height + offset;
    x =
      align === "start"
        ? anchor.left
        : align === "end"
          ? anchor.left + anchor.width - width
          : anchor.left + anchor.width / 2 - width / 2;
  } else {
    x = side === "left" ? anchor.left - offset - width : anchor.left + anchor.width + offset;
    y =
      align === "start"
        ? anchor.top
        : align === "end"
          ? anchor.top + anchor.height - height
          : anchor.top + anchor.height / 2 - height / 2;
  }
  // Shift (cross axis) and clamp (main axis, when neither side had room).
  x = clamp(x, minX, Math.max(minX, maxX));
  y = clamp(y, minY, Math.max(minY, maxY));

  const mainRoom = Math.max(0, room(side, anchor, viewport, offset, padding));
  return {
    x,
    y,
    side,
    maxWidth: vertical(side) ? Math.max(0, viewport.width - 2 * padding) : mainRoom,
    maxHeight: vertical(side) ? mainRoom : Math.max(0, viewport.height - 2 * padding),
  };
}

/** The visible area: the visual viewport (pinch zoom, on-screen keyboard) when the engine has one. */
export function visibleViewport(): Rect {
  const vv = window.visualViewport;
  if (vv !== null && vv !== undefined) {
    return { left: vv.offsetLeft, top: vv.offsetTop, width: vv.width, height: vv.height };
  }
  return { left: 0, top: 0, width: window.innerWidth, height: window.innerHeight };
}

export interface FloatingOptions {
  open: boolean;
  /** The anchor element; read at measure time. */
  anchor: RefObject<Element | null>;
  /** The floating box; it is positioned `fixed` through inline styles. */
  floating: RefObject<HTMLElement | null>;
  side?: Side;
  align?: Align;
  offset?: number;
  padding?: number;
  /** Makes the box at least as wide as the anchor (drop-down lists). */
  matchWidth?: boolean;
  /** Upper bound of the box height in CSS pixels (the room left in the viewport still applies). */
  maxHeight?: number;
}

// useLayoutEffect warns during server rendering; this package renders on the client, but stay safe.
const useIsomorphicLayoutEffect = typeof window === "undefined" ? useEffect : useLayoutEffect;

/**
 * Keeps `floating` next to `anchor` while `open`. One measurement pass per update: the box is reset to its
 * natural size, measured, placed with `transform`, and constrained with max-width / max-height so long
 * content scrolls inside the viewport instead of leaving it.
 */
export function useFloatingPosition({
  open,
  anchor,
  floating,
  side = "bottom",
  align = "center",
  offset = 6,
  padding = 8,
  matchWidth = false,
  maxHeight: heightCap = Number.POSITIVE_INFINITY,
}: FloatingOptions): void {
  useIsomorphicLayoutEffect(() => {
    if (!open) return undefined;
    const box = floating.current;
    if (box === null) return undefined;
    let frame = 0;

    const place = () => {
      frame = 0;
      const target = anchor.current;
      if (target === null || !box.isConnected) return;
      const rect = target.getBoundingClientRect();
      const viewport = visibleViewport();
      box.style.position = "fixed";
      box.style.left = "0px";
      box.style.top = "0px";
      box.style.maxWidth = `${Math.max(0, viewport.width - 2 * padding)}px`;
      box.style.maxHeight = `${Math.min(Math.max(0, viewport.height - 2 * padding), heightCap)}px`;
      if (matchWidth) box.style.minWidth = `${rect.width}px`;
      const size = { width: box.offsetWidth, height: box.offsetHeight };
      const placement = computePlacement({
        anchor: { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
        size,
        viewport,
        side,
        align,
        offset,
        padding,
      });
      box.style.maxWidth = `${placement.maxWidth}px`;
      box.style.maxHeight = `${Math.min(placement.maxHeight, heightCap)}px`;
      box.style.transform = `translate(${Math.round(placement.x)}px, ${Math.round(placement.y)}px)`;
      box.setAttribute("data-side", placement.side);
      box.style.visibility = "visible";
    };
    const schedule = () => {
      if (frame === 0) frame = requestAnimationFrame(place);
    };

    box.style.visibility = "hidden";
    place();
    window.addEventListener("resize", schedule);
    window.addEventListener("scroll", schedule, true);
    window.visualViewport?.addEventListener("resize", schedule);
    window.visualViewport?.addEventListener("scroll", schedule);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(schedule);
    observer?.observe(box);
    return () => {
      if (frame !== 0) cancelAnimationFrame(frame);
      window.removeEventListener("resize", schedule);
      window.removeEventListener("scroll", schedule, true);
      window.visualViewport?.removeEventListener("resize", schedule);
      window.visualViewport?.removeEventListener("scroll", schedule);
      observer?.disconnect();
    };
  }, [open, anchor, floating, side, align, offset, padding, matchWidth, heightCap]);
}
