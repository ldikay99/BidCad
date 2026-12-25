// The handle on what is selected in the 3D view: arrows and a ring to move and turn things without a
// command. Each pull is one step of undo, and Escape puts things back.
import { expect as base, type Page, test } from "@playwright/test";
import { clickAt } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { arrow, grab, onRing, type Point, pull, seen } from "../support/handle.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 40_000 });

const shots = process.env.HANDLE_SHOTS;

test.use({ actionTimeout: 40_000 });

async function shot(page: Page, name: string): Promise<void> {
  if (shots === undefined) return;
  // Without a graphics card the picture comes a moment later.
  await page.waitForTimeout(2500);
  await page.screenshot({ path: `${shots}/${name}.png` });
}

function watch(page: Page): string[] {
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  return errors;
}

async function show(page: Page, view: "3D view" | "2D drawing", card = false): Promise<void> {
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

const selected = (page: Page, n: number) =>
  expect(page.getByText(`${n} object${n === 1 ? "" : "s"} selected`).first()).toBeVisible();

/** Whether something is at a place of the plan. */
async function isAt(page: Page, x: number, y: number, there: boolean): Promise<void> {
  await page.keyboard.press("Escape");
  await selected(page, 0);
  await clickAt(page, x, y);
  await selected(page, there ? 1 : 0);
  await page.keyboard.press("Escape");
}

/** A cupboard of 1 x 0.6 m, 0.9 high, with its middle at (0.5, 0.3), between two pillars far away. */
async function furnished(page: Page): Promise<void> {
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "box 0,0 1,0.6 0.9");
  await typeCommand(page, "box 6,4 6.3,4.3 2.5");
  await typeCommand(page, "box -5,-3.4 -5.3,-3.7 2.5");
  await typeCommand(page, "zoom e");
}

const FOOT: Point = [0.5, 0.3, 0];

test("a piece of furniture is moved and turned with the handle, one step each", async ({ page }) => {
  test.setTimeout(300_000);
  const errors = watch(page);
  await furnished(page);
  await show(page, "3D view", true);
  let s = await seen(page);
  const front = s.at([0.5, 0.3, 0.9]);
  await page.mouse.click(front.x, front.y);
  await selected(page, 1);
  await shot(page, "a1-selected");

  // Two metres to the right by the red arrow.
  s = await seen(page);
  await grab(page, [arrow(s, FOOT, 0), arrow(s, FOOT, 0, 2)]);
  await shot(page, "a2-moving");
  await page.mouse.up();
  await selected(page, 1);
  await shot(page, "a3-moved");

  // It has gone there in the plan as well, and one undo brings it back.
  await show(page, "2D drawing");
  await isAt(page, 2.0, 0, true);
  await isAt(page, 0.5, 0, false);
  await typeCommand(page, "u");
  await isAt(page, 0, 0.3, true);
  await isAt(page, 2.9, 0, false);

  // A quarter of a turn: the ring from its near side round to the right.
  await show(page, "3D view");
  s = await seen(page);
  const top = s.at([0.5, 0.3, 0.9]);
  await page.mouse.click(top.x, top.y);
  await selected(page, 1);
  await grab(
    page,
    [0, 15, 30, 45, 60, 75, 90].map((a) => onRing(s, FOOT, 225 + a)),
  );
  await shot(page, "a4-turning");
  await page.mouse.up();
  await shot(page, "a5-turned");
  await show(page, "2D drawing");
  // 0.6 x 1 now: from (0.2, -0.2) to (0.8, 0.8).
  await isAt(page, 0.5, 0.8, true);
  await isAt(page, 0, 0.3, false);
  await typeCommand(page, "u");
  await isAt(page, 0, 0.3, true);
  expect(errors).toEqual([]);
});

test("Escape puts back what is pulled", async ({ page }) => {
  test.setTimeout(240_000);
  const errors = watch(page);
  await furnished(page);
  await show(page, "3D view", true);
  const s = await seen(page);
  const top = s.at([0.5, 0.3, 0.9]);
  await page.mouse.click(top.x, top.y);
  await selected(page, 1);
  await grab(page, [arrow(s, FOOT, 1), arrow(s, FOOT, 1, 2)]);
  await page.keyboard.press("Escape");
  await page.mouse.up();
  // Beside the handle the hand still turns the view.
  const before = await page.getByTestId("view-cube").getAttribute("data-camera");
  await pull(page, [
    { x: 300, y: 250 },
    { x: 400, y: 250 },
  ]);
  await expect
    .poll(async () => await page.getByTestId("view-cube").getAttribute("data-camera"))
    .not.toBe(before);
  await show(page, "2D drawing");
  await isAt(page, 0, 0.3, true);
  await isAt(page, 0.5, 2.0, false);
  expect(errors).toEqual([]);
});
