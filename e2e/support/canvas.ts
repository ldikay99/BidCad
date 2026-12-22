// Pointing at drawing points on the canvas: the overlay layer carries the engine's view
// (`data-view="cx,cy,pixelSize,width,height"`), so tests click drawing coordinates, not pixels.
import { expect, type Locator, type Page } from "@playwright/test";

export function canvas(page: Page): Locator {
  return page.locator("canvas#bc-canvas");
}

export function properties(page: Page): Locator {
  return page.getByRole("region", { name: "Properties" });
}

interface ViewInfo {
  cx: number;
  cy: number;
  pixelSize: number;
  width: number;
  height: number;
  /** Where the plan begins on the canvas, with the 3D view beside it. */
  x: number;
  y: number;
}

async function viewOf(page: Page): Promise<ViewInfo> {
  const overlays = page.getByTestId("canvas-overlays");
  await expect(overlays).toHaveAttribute("data-view", /,/);
  const [cx, cy, pixelSize, width, height, x, y] = ((await overlays.getAttribute("data-view")) ?? "")
    .split(",")
    .map(Number);
  return {
    cx: cx ?? 0,
    cy: cy ?? 0,
    pixelSize: pixelSize ?? 1,
    width: width ?? 0,
    height: height ?? 0,
    x: x ?? 0,
    y: y ?? 0,
  };
}

/** The page position of drawing point (x, y). */
export async function screenPoint(page: Page, x: number, y: number): Promise<{ x: number; y: number }> {
  const v = await viewOf(page);
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  return {
    x: box.x + v.x + v.width / 2 + (x - v.cx) / v.pixelSize,
    y: box.y + v.y + v.height / 2 - (y - v.cy) / v.pixelSize,
  };
}

/** Moves the pointer to drawing point (x, y) in a few steps (the engine sees every move). */
export async function moveTo(page: Page, x: number, y: number): Promise<void> {
  const p = await screenPoint(page, x, y);
  await page.mouse.move(p.x, p.y, { steps: 4 });
}

/** Clicks drawing point (x, y). */
export async function clickAt(page: Page, x: number, y: number): Promise<void> {
  await moveTo(page, x, y);
  await page.mouse.down();
  await page.mouse.up();
}

/**
 * Presses at one drawing point and releases at another (press-and-drag). Both page positions are computed
 * before the button goes down, so the press is followed by the first move immediately: a page round trip
 * between them (slow under machine load) would outlast the press-hold threshold and turn the press into a lasso.
 */
export async function dragFrom(page: Page, from: [number, number], to: [number, number]): Promise<void> {
  const start = await screenPoint(page, from[0], from[1]);
  const end = await screenPoint(page, to[0], to[1]);
  await page.mouse.move(start.x, start.y, { steps: 4 });
  await page.mouse.down();
  await page.mouse.move(end.x, end.y, { steps: 8 });
  await page.mouse.up();
}
