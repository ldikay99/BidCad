// The handle on what is selected in the 3D view: where its parts are on the page, worked out from the
// camera the view cube tells (`data-camera`) the way anybody sees them, and pulling them with the mouse.
import { expect, type Page } from "@playwright/test";
import { canvas } from "./canvas.ts";

export type Point = [number, number, number];
export type Place = { x: number; y: number };

/** Length of an arrow, radius of the ring about the upright axis and of the other two, pixels. */
export const ARROW = 74;
export const RING = 102;
export const ARC = 60;
/** The view's angle across its larger side, radians. */
const FOV = 0.9;

const dot = (a: Point, b: Point) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

interface Seen {
  /** Where a point of the drawing is on the page. */
  at(p: Point): Place;
  /** Drawing units a pixel is at a point. */
  pixel(p: Point): number;
}

/** How the 3D view sees the drawing now; it fills the whole canvas unless `half` says where it is on it. */
export async function seen(
  page: Page,
  half?: { x: number; y: number; width: number; height: number },
): Promise<Seen> {
  const cube = page.getByTestId("view-cube");
  await expect(cube).toHaveAttribute("data-camera", /,/);
  // Until it stands still.
  let last = "";
  await expect
    .poll(
      async () => {
        const now = (await cube.getAttribute("data-camera")) ?? "";
        const same = now === last;
        last = now;
        return same;
      },
      { intervals: [250], timeout: 30_000 },
    )
    .toBe(true);
  const [azimuth = 0, elevation = 0, distance = 1, tx = 0, ty = 0, tz = 0] = last.split(",").map(Number);
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  const view = half ? { x: box.x + half.x, y: box.y + half.y, width: half.width, height: half.height } : box;
  const [a, e] = [(azimuth * Math.PI) / 180, (elevation * Math.PI) / 180];
  const right: Point = [Math.cos(a), -Math.sin(a), 0];
  const forward: Point = [Math.sin(a) * Math.cos(e), Math.cos(a) * Math.cos(e), -Math.sin(e)];
  const up: Point = [Math.sin(a) * Math.sin(e), Math.cos(a) * Math.sin(e), Math.cos(e)];
  const eye: Point = [tx - forward[0] * distance, ty - forward[1] * distance, tz - forward[2] * distance];
  const large = Math.max(view.width, view.height);
  const from = (p: Point): Point => [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2]];
  const pixel = (p: Point) => (2 * Math.tan(FOV / 2) * dot(from(p), forward)) / large;
  return {
    pixel,
    at(p) {
      const d = from(p);
      const k = 1 / pixel(p);
      return {
        x: view.x + view.width / 2 + dot(d, right) * k,
        y: view.y + view.height / 2 - dot(d, up) * k,
      };
    },
  };
}

/** The place of an arrow of the handle at `at` (drawing units), near its tip; `by`: when it was pulled so far. */
export function arrow(s: Seen, at: Point, axis: 0 | 1 | 2, by = 0): Place {
  const p: Point = [...at];
  p[axis] += ARROW * s.pixel(at) + by;
  return s.at(p);
}

/** A place on the ring about the upright axis, `degrees` from +X. */
export function onRing(s: Seen, at: Point, degrees: number): Place {
  const [a, r] = [(degrees * Math.PI) / 180, RING * s.pixel(at)];
  return s.at([at[0] + Math.cos(a) * r, at[1] + Math.sin(a) * r, at[2]]);
}

/** Presses at the first place and moves over the others; the button stays down. */
export async function grab(page: Page, places: Place[]): Promise<void> {
  const [first, ...rest] = places;
  if (!first) return;
  await page.mouse.move(first.x, first.y, { steps: 2 });
  await page.mouse.down();
  for (const p of rest) await page.mouse.move(p.x, p.y, { steps: 6 });
}

export async function pull(page: Page, places: Place[]): Promise<void> {
  await grab(page, places);
  await page.mouse.up();
}
