// A door knows how it opens: its slider and buttons in the properties, a double click in the 3D view, and
// undo. All of them change the same drawing.
import { expect as base, test } from "@playwright/test";
import { canvas } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 40_000 });

test("open a double door with its slider, a button, a double click, and undo", async ({ page }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));

  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "wall 0,0 6,0 ");
  await typeCommand(page, "door kind double width 1.8 3,0 3,1");
  await page.keyboard.press("Escape");
  await typeCommand(page, "selectall");
  const part = page.getByRole("region", { name: "Opens and closes" });
  const first = part.getByRole("slider", { name: /How far open: Active leaf/ });
  const second = part.getByRole("slider", { name: /How far open: Second leaf/ });
  await expect(first).toHaveAttribute("aria-valuetext", "0%");

  // The slider moves one leaf, and the second one makes the first give way.
  await first.focus();
  await page.keyboard.press("End");
  await expect(first).toHaveAttribute("aria-valuetext", "100%");
  await expect(second).toHaveAttribute("aria-valuetext", "0%");
  await part.getByRole("button", { name: "Close all" }).click();
  await expect(first).toHaveAttribute("aria-valuetext", "0%");
  await part.getByRole("button", { name: "Open all" }).click();
  await expect(second).toHaveAttribute("aria-valuetext", "100%");
  await typeCommand(page, "undo");
  await expect(second).toHaveAttribute("aria-valuetext", "0%");

  // In the 3D view the pointer says what a double click does, and it does it.
  await page
    .getByRole("group", { name: "View mode" })
    .first()
    .getByRole("button", { name: "3D view" })
    .click();
  await expect(page.getByTestId("view-cube")).toBeVisible();
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  // The door is in the middle of the wall: somewhere around the middle of the view there is a leaf.
  const hint = page.getByTestId("hand-hint");
  const spots = [0, 0.03, -0.03, 0.06, -0.06, 0.09, -0.09].flatMap((y) =>
    [0, 0.04, -0.04].map((x) => [0.5 + x, 0.5 + y]),
  );
  let over: number[] | undefined;
  await expect
    .poll(async () => {
      for (const [x = 0, y = 0] of spots) {
        await page.mouse.move(box.x + box.width * x, box.y + box.height * y, { steps: 2 });
        await page.waitForTimeout(150);
        if (await hint.isVisible()) {
          over = [x, y];
          return true;
        }
      }
      return false;
    })
    .toBe(true);
  const [x = 0, y = 0] = over ?? [];
  await page.mouse.dblclick(box.x + box.width * x, box.y + box.height * y);
  await typeCommand(page, "selectall");
  await expect
    .poll(async () =>
      [await first.getAttribute("aria-valuetext"), await second.getAttribute("aria-valuetext")].includes(
        "100%",
      ),
    )
    .toBe(true);
  expect(errors).toEqual([]);
});
