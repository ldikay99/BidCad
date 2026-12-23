// Walking through a model like somebody who never did: go inside, click the floor, walk with the keys, find
// that walls stop you, and leave. The place is read from the little plan of the walking bar.
import { expect as base, type Page, test } from "@playwright/test";
import { canvas } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 40_000 });

/** Where one stands and looks: drawing units, and degrees clockwise from north. */
async function place(page: Page): Promise<{ x: number; y: number; turn: number }> {
  const text = (await page.getByTestId("walk-plan-mark").getAttribute("transform")) ?? "";
  const [x = 0, y = 0, turn = 0] = (text.match(/-?[\d.]+(?:e-?\d+)?/g) ?? []).map(Number);
  return { x, y: -y, turn };
}

/** The place once it stays the same. */
async function still(page: Page) {
  let last = await place(page);
  let same = 0;
  await expect
    .poll(
      async () => {
        const now = await place(page);
        same = JSON.stringify(now) === JSON.stringify(last) ? same + 1 : 0;
        last = now;
        return same;
      },
      { intervals: [500] },
    )
    .toBeGreaterThanOrEqual(4);
  return last;
}

const apart = (a: { x: number; y: number }, b: { x: number; y: number }) => Math.hypot(a.x - b.x, a.y - b.y);

test("walk in by a click, by keys, not through a wall, and leave", async ({ page }) => {
  test.setTimeout(300_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));

  // One room of 6 m by 4.5 m, in millimetres.
  await openWorkbench(page);
  await typeCommand(page, "insunits 4");
  await typeCommand(page, "-layer M A-WALL ");
  await typeCommand(page, "rectang 0,0 6000,4500");
  await typeCommand(page, "rectang 200,200 5800,4300");
  await typeCommand(page, "zoom e");
  await page.getByRole("button", { name: "3D from Plan" }).click();
  const panel = page.getByRole("dialog", { name: "3D from Plan" });
  await panel.getByRole("button", { name: "Create 3D model" }).click();
  await expect(panel).toBeHidden();
  await page.getByRole("button", { name: "Go inside" }).click();
  const bar = page.getByRole("region", { name: "Walking" });
  await expect(bar).toBeVisible();
  await expect(bar.getByRole("button", { name: "Plan: click to go there" })).toBeVisible();

  // Inside the room, and how to walk is said at the side.
  const first = await still(page);
  const inside = (p: { x: number; y: number }) => p.x > 200 && p.x < 5800 && p.y > 200 && p.y < 4300;
  expect(inside(first)).toBe(true);
  const hint = page.getByRole("region", { name: "How to walk" });
  await hint.getByRole("button", { name: "Got it" }).click();
  await expect(hint).toBeHidden();

  // A click on the floor ahead: one walks there, without selecting anything.
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.8, { steps: 4 });
  await page.mouse.down();
  await page.mouse.up();
  await expect.poll(async () => apart(await place(page), first)).toBeGreaterThan(300);
  const second = await still(page);
  expect(inside(second)).toBe(true);
  const chosen = page.getByRole("region", { name: "Properties" });
  await expect(chosen).toContainText("0 objects selected");

  // The wall ahead leads there too; only with Ctrl a click selects it.
  const ahead = { x: box.x + box.width * 0.5, y: box.y + box.height * 0.35 };
  await page.mouse.click(ahead.x, ahead.y);
  await expect.poll(async () => apart(await place(page), second)).toBeGreaterThan(200);
  const before = await still(page);
  expect(inside(before)).toBe(true);
  await expect(chosen).toContainText("0 objects selected");
  await page.keyboard.down("Control");
  await page.mouse.click(ahead.x, ahead.y);
  await page.keyboard.up("Control");
  await expect(chosen).toContainText("1 object selected");
  expect(apart(await place(page), before)).toBeLessThan(1);
  await page.keyboard.down("s");
  await expect.poll(async () => apart(await place(page), before)).toBeGreaterThan(700);
  await page.keyboard.up("s");
  const free = await still(page);

  // The keys, held against the wall for a long time: it stops one, and does not let go.
  await page.keyboard.down("w");
  await expect.poll(async () => apart(await place(page), free)).toBeGreaterThan(200);
  await still(page);
  await page.keyboard.up("w");
  const wall = await place(page);
  expect(inside(wall)).toBe(true);
  // Back again, by an arrow key.
  await page.keyboard.down("ArrowDown");
  await expect.poll(async () => apart(await place(page), wall)).toBeGreaterThan(400);
  await page.keyboard.up("ArrowDown");

  // The bar: faster, smaller, and away.
  await bar.getByRole("button", { name: "Fast" }).click();
  await expect(bar.getByRole("button", { name: "Fast" })).toHaveAttribute("aria-pressed", "true");
  await bar.getByRole("button", { name: "Make this bar small" }).click();
  await expect(bar.getByRole("button")).toHaveCount(1);
  await bar.getByRole("button", { name: "Walking" }).click();
  await bar.getByRole("button", { name: "Leave" }).click();
  await expect(bar).toBeHidden();
  await expect(page.getByRole("group", { name: "Move the view" })).toBeVisible();
  expect(errors).toEqual([]);
});
