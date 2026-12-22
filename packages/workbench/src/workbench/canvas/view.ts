import type { Point, View } from "@bidcad/engine-client";

/**
 * Where a drawing point appears on the canvas, in CSS pixels from its top-left corner, under the
 * engine's view (centre, visible height, size and place of the plan on the canvas). The engine owns the view; the interface only
 * maps points with it to place overlays (tooltips, dynamic input, grip menus) beside drawing points.
 */
export function worldToScreen(view: View, p: Point): Point {
  const px = view.pixelSize > 0 ? view.pixelSize : 1;
  return {
    x: (view.origin?.x ?? 0) + view.viewportWidth / 2 + (p.x - view.center.x) / px,
    y: (view.origin?.y ?? 0) + view.viewportHeight / 2 - (p.y - view.center.y) / px,
  };
}

/** The drawing point under a canvas pixel (the inverse of `worldToScreen`). */
export function screenToWorld(view: View, p: Point): Point {
  const px = view.pixelSize > 0 ? view.pixelSize : 1;
  return {
    x: view.center.x + (p.x - (view.origin?.x ?? 0) - view.viewportWidth / 2) * px,
    y: view.center.y - (p.y - (view.origin?.y ?? 0) - view.viewportHeight / 2) * px,
  };
}

/** The view as one attribute value (`cx,cy,pixelSize,width,height`, and where
 * the plan begins on the canvas beside the 3D view), for tests that point at drawing points. */
export function viewAttribute(view: View | null): string | undefined {
  if (view === null) return undefined;
  const { center, pixelSize, viewportWidth, viewportHeight, origin } = view;
  return [
    center.x,
    center.y,
    pixelSize,
    viewportWidth,
    viewportHeight,
    ...(origin ? [origin.x, origin.y] : []),
  ].join(",");
}
