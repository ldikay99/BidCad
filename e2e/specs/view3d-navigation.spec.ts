// Moving in the 3D view the way anyone tries it: drag, right drag, wheel, double click, arrow keys and
// the buttons on screen; then going inside, walking and coming back. A model is made from a small plan.
import { expect as base, type Page, test } from "@playwright/test";
import { canvas } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { commandLine, openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 30_000 });

interface Camera {
  azimuth: number;
  elevation: number;
  distance: number;
  target: [number, number, number];
}

/** Where the camera is, as the view cube says. */
async function camera(page: Page): Promise<Camera> {
  const text = (await page.getByTestId("view-cube").getAttribute("data-camera")) ?? "";
  const [azimuth = 0, elevation = 0, distance = 0, x = 0, y = 0, z = 0] = text.split(",").map(Number);
  return { azimuth, elevation, distance, target: [x, y, z] };
}

const apart = (a: Camera, b: Camera) => Math.hypot(...a.target.map((v, i) => v - (b.target[i] ?? 0)));

/**
 * The camera once it stands still: a view a button asks for is reached smoothly, and a busy machine draws
 * what was asked for some time later.
 */
async function settled(page: Page): Promise<Camera> {
  let last = await camera(page);
  let same = 0;
  await expect
    .poll(
      async () => {
        const now = await camera(page);
        same = JSON.stringify(now) === JSON.stringify(last) ? same + 1 : 0;
        last = now;
        return same;
      },
      { intervals: [500] },
    )
    .toBeGreaterThanOrEqual(4);
  return last;
}

/** Presses `button` in the middle of the canvas, moves by (dx, dy) and lets go. */
async function drag(page: Page, dx: number, dy: number, button: "left" | "right" = "left"): Promise<void> {
  const { x, y } = await middle(page);
  await page.mouse.move(x, y);
  await page.mouse.down({ button });
  await page.mouse.move(x + dx, y + dy, { steps: 6 });
  await page.mouse.up({ button });
}

async function middle(page: Page): Promise<{ x: number; y: number }> {
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

/** A house of one room, 6 m by 4.5 m, in millimetres: outer and inner face of its walls. */
async function openHouse(page: Page): Promise<void> {
  await openWorkbench(page);
  await typeCommand(page, "insunits 4");
  await typeCommand(page, "-layer M A-WALL ");
  await typeCommand(page, "rectang 0,0 6000,4500");
  await typeCommand(page, "rectang 200,200 5800,4300");
  await typeCommand(page, "zoom e");
  await page.getByRole("button", { name: "3D from Plan" }).click();
  const panel = page.getByRole("dialog", { name: "3D from Plan" });
  const create = panel.getByRole("button", { name: "Create 3D model" });
  await expect(create).toBeEnabled({ timeout: 30_000 });
  await create.click();
  await expect(panel).toBeHidden({ timeout: 30_000 });
  await expect(page.getByRole("group", { name: "Move the view" })).toBeVisible({ timeout: 30_000 });
}

test("the 3D view moves with the mouse, the keys and the buttons", async ({ page }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  await openHouse(page);

  // The first time it explains itself.
  const card = page.getByRole("region", { name: "How to move in 3D" });
  await expect(card).toContainText("Right drag");
  await card.getByRole("button", { name: "Got it" }).click();
  await expect(card).toBeHidden();
  // The controls stay at hand, and nothing is still said to be on its way.
  await expect(
    page.getByRole("group", { name: "Move the view" }).getByRole("button", { name: "Slide", exact: true }),
  ).toBeVisible();
  await expect(page.getByTestId("loading")).toHaveCount(0);
  const start = await settled(page);

  // Drag turns.
  await drag(page, 120, 0);
  await expect.poll(async () => Math.abs((await camera(page)).azimuth - start.azimuth)).toBeGreaterThan(10);
  const turned = await settled(page);
  expect(turned.distance).toBeCloseTo(start.distance, 0);

  // Right drag slides, and opens no menu.
  await drag(page, 100, 40, "right");
  await expect.poll(async () => apart(await camera(page), turned)).toBeGreaterThan(200);
  const slid = await settled(page);
  expect(slid.azimuth).toBeCloseTo(turned.azimuth, 1);
  await expect(page.getByRole("menu")).toHaveCount(0);

  // A right click without moving opens it as before.
  await page.mouse.click((await middle(page)).x, (await middle(page)).y, { button: "right" });
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toHaveCount(0);

  // The wheel comes closer.
  const at = await middle(page);
  await page.mouse.move(at.x, at.y);
  await page.mouse.wheel(0, -240);
  await expect.poll(async () => (await camera(page)).distance).toBeLessThan(slid.distance * 0.95);

  // The keys, once the canvas has the focus and nothing is typed: arrows turn, Home shows everything.
  const near = await settled(page);
  await page.keyboard.down("ArrowRight");
  await expect.poll(async () => Math.abs((await camera(page)).azimuth - near.azimuth)).toBeGreaterThan(5);
  await page.keyboard.up("ArrowRight");
  await page.keyboard.press("Home");
  await expect
    .poll(async () => Math.abs((await camera(page)).distance / start.distance - 1))
    .toBeLessThan(0.3);

  // Letters still go to the command line, and with text in it Home belongs to the text.
  await page.keyboard.type("lin");
  await expect(commandLine(page)).toHaveValue("lin");
  const typing = await settled(page);
  await page.keyboard.press("Home");
  expect(await settled(page)).toEqual(typing);
  await page.keyboard.press("Escape");
  await expect(commandLine(page)).toHaveValue("");

  // The buttons: what dragging does, and closer.
  const moves = page.getByRole("group", { name: "Move the view" });
  await moves.getByRole("button", { name: "Slide", exact: true }).click();
  await expect(moves.getByRole("button", { name: "Slide", exact: true })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  const before = await settled(page);
  await drag(page, 80, 0);
  await expect.poll(async () => apart(await camera(page), before)).toBeGreaterThan(200);
  expect((await settled(page)).azimuth).toBeCloseTo(before.azimuth, 1);
  await moves.getByRole("button", { name: "Turn", exact: true }).click();
  const farther = await settled(page);
  await moves.getByRole("button", { name: "Zoom in" }).click({ delay: 200 });
  await expect.poll(async () => (await camera(page)).distance).toBeLessThan(farther.distance);

  expect(errors).toEqual([]);
});

test("going inside, walking and coming back to the view before", async ({ page }) => {
  test.setTimeout(240_000);
  await openHouse(page);
  const outside = await settled(page);
  await page.getByRole("button", { name: "Go inside" }).click();
  const walking = page.getByRole("region", { name: "Walking" });
  await expect(walking).toBeVisible({ timeout: 30_000 });
  const inside = await settled(page);
  expect(Math.abs(inside.elevation)).toBeLessThan(20);

  await page.keyboard.down("w");
  await expect.poll(async () => apart(await camera(page), inside)).toBeGreaterThan(200);
  await page.keyboard.up("w");

  await page.keyboard.press("Escape");
  await expect(walking).toBeHidden();
  await expect.poll(async () => apart(await camera(page), outside)).toBeLessThan(5);
  expect((await settled(page)).distance).toBeCloseTo(outside.distance, 0);
});
