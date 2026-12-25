// The handle on what is selected in the 3D view: where its parts are on the page, worked out from the
// camera the view cube tells (`data-camera`) the way anybody sees them, and pulling them with the mouse.
import { expect as base, type Page } from "@playwright/test";
import { canvas, clickAt } from "./canvas.ts";
import { isConsoleError } from "./console.ts";
import { commandLine } from "./workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 40_000 });

export type Point = [number, number, number];
export type Place = { x: number; y: number };

/** Length of an arrow, radius of the ring about the upright axis and of the other two, pixels. */
export const ARROW = 74;
export const RING = 102;
export const ARC = 60;
/** What stays free around the middle of the handle, and what the tools at the bottom cover, pixels. */
const MARGIN = 56;
const TOOLS = 84;
/** The view's angle across its larger side, radians. */
const FOV = 0.9;

const dot = (a: Point, b: Point) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

interface Seen {
  /** Where a point of the drawing is on the page. */
  at(p: Point): Place;
  /** Drawing units a pixel is at a point. */
  pixel(p: Point): number;
  /** How far beside its point a handle stands, because the point is at the edge or under the tools. */
  aside(p: Point): Place;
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
  const at = (p: Point): Place => {
    const d = from(p);
    const k = 1 / pixel(p);
    return {
      x: view.x + view.width / 2 + dot(d, right) * k,
      y: view.y + view.height / 2 - dot(d, up) * k,
    };
  };
  const fit = (v: number, most: number, end: number) =>
    most > MARGIN + end ? Math.min(Math.max(v, MARGIN), most - end) : most / 2;
  return {
    pixel,
    at,
    aside(p) {
      const q = at(p);
      return {
        x: view.x + fit(q.x - view.x, view.width, MARGIN) - q.x,
        y: view.y + fit(q.y - view.y, view.height, MARGIN + TOOLS) - q.y,
      };
    },
  };
}

/** The place of an arrow of the handle at `at` (drawing units), near its tip; `by`: when it was pulled so far. */
export function arrow(s: Seen, at: Point, axis: 0 | 1 | 2, by = 0): Place {
  const p: Point = [...at];
  p[axis] += ARROW * s.pixel(at) + by;
  const [q, aside] = [s.at(p), s.aside(at)];
  return { x: q.x + aside.x, y: q.y + aside.y };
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

export function watch(page: Page): string[] {
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  return errors;
}

export async function show(page: Page, view: "3D view" | "2D drawing", card = false): Promise<void> {
  await page.getByRole("group", { name: "View mode" }).first().getByRole("button", { name: view }).click();
  if (view === "3D view") {
    await expect(page.getByTestId("view-cube")).toBeVisible();
    if (!card) return;
    await page
      .getByRole("region", { name: "How to move in 3D" })
      .getByRole("button", { name: "Got it" })
      .click();
  } else await expect(page.getByTestId("view-cube")).toBeHidden();
}

/** How many are selected, as Properties says; on a small screen that is in a drawer, opened to read it. */
export async function selected(page: Page, n: number): Promise<void> {
  const text = `${n} object${n === 1 ? "" : "s"} selected`;
  const region = page.getByRole("region", { name: /^Properties$/ });
  const drawer = (await region.count()) === 0;
  if (drawer) await page.getByRole("button", { name: /^Properties$/ }).click();
  await expect(region).toContainText(text);
  if (!drawer) return;
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).first().click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
}

/** Whether something is at a place of the plan. */
export async function isAt(page: Page, x: number, y: number, there: boolean): Promise<void> {
  await page.keyboard.press("Escape");
  await selected(page, 0);
  await clickAt(page, x, y);
  await selected(page, there ? 1 : 0);
  await page.keyboard.press("Escape");
}

/** Runs a command with its parameters from the command line, as somebody who pastes it. */
export async function run(page: Page, id: string, params: object): Promise<void> {
  const line = commandLine(page);
  await line.fill(`${id} ${JSON.stringify(params)}`);
  await line.press("Enter");
  await expect(line).toHaveValue("");
}
