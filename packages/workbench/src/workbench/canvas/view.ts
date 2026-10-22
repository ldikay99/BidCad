import type { Point, View } from "@bidcad/engine-client";

/**
 * Where a drawing point appears on the canvas, in CSS pixels from its top-left corner, under the
 * engine's view (centre, visible height, canvas size). The engine owns the view; the interface only
 * maps points with it to place overlays (tooltips, dynamic input, grip menus) beside drawing points.
 */
export function worldToScreen(view: View, p: Point): Point {
  const px = view.pixelSize > 0 ? view.pixelSize : 1;
  return {
    x: view.viewportWidth / 2 + (p.x - view.center.x) / px,
    y: view.viewportHeight / 2 - (p.y - view.center.y) / px,
  };
}

/** The drawing point under a canvas pixel (the inverse of `worldToScreen`). */
export function screenToWorld(view: View, p: Point): Point {
  const px = view.pixelSize > 0 ? view.pixelSize : 1;
  return {
    x: view.center.x + (p.x - view.viewportWidth / 2) * px,
    y: view.center.y - (p.y - view.viewportHeight / 2) * px,
  };
}

/** The view as one attribute value (`cx,cy,pixelSize,width,height`), for tests that point at drawing points. */
export function viewAttribute(view: View | null): string | undefined {
  if (view === null) return undefined;
  return [view.center.x, view.center.y, view.pixelSize, view.viewportWidth, view.viewportHeight].join(",");
}
