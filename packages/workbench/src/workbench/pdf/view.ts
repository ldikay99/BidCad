// Zoom and pan of the large view: pure geometry of the screen, nothing of the drawing.

export interface View {
  /** 1 shows the whole sheet. */
  readonly zoom: number;
  /** Where the sheet's centre is, from the view's centre, in CSS pixels. */
  readonly x: number;
  readonly y: number;
}

export interface Box {
  readonly width: number;
  readonly height: number;
}

export const FIT: View = { zoom: 1, x: 0, y: 0 };
export const MAX_ZOOM = 12;

/** The size of a sheet of this shape that fits the box whole, with a small margin. */
export function fitted(box: Box, shape: Box): Box {
  const scale = Math.min(box.width / shape.width, box.height / shape.height) * 0.96;
  if (!Number.isFinite(scale) || scale <= 0) return { width: 0, height: 0 };
  return { width: shape.width * scale, height: shape.height * scale };
}

/** Never lets the sheet leave the view. */
export function clamp(view: View, box: Box, sheet: Box): View {
  const zoom = Math.min(Math.max(view.zoom, 1), MAX_ZOOM);
  if (zoom === 1) return FIT;
  const slackX = Math.max(0, (sheet.width * zoom - box.width) / 2) + box.width * 0.1;
  const slackY = Math.max(0, (sheet.height * zoom - box.height) / 2) + box.height * 0.1;
  return {
    zoom,
    x: Math.min(Math.max(view.x, -slackX), slackX),
    y: Math.min(Math.max(view.y, -slackY), slackY),
  };
}

/** Zooms by `factor` with the point (`px`, `py`, from the view's centre) staying where it is. */
export function zoomAt(view: View, factor: number, px: number, py: number, box: Box, sheet: Box): View {
  const zoom = Math.min(Math.max(view.zoom * factor, 1), MAX_ZOOM);
  const k = zoom / view.zoom;
  return clamp({ zoom, x: px - (px - view.x) * k, y: py - (py - view.y) * k }, box, sheet);
}

const SIDES = [1024, 1600, 2400, 3200, 4096] as const;

/** The longer side of the picture to ask for, so that it is sharp at this size: a few steps only. */
export function pictureSide(sheet: Box, zoom: number, pixelRatio: number): number {
  const wanted = Math.max(sheet.width, sheet.height) * zoom * pixelRatio;
  return SIDES.find((side) => side >= wanted) ?? 4096;
}
