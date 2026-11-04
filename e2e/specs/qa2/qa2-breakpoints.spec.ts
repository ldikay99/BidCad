// QA-2 breakpoint contract (docs/qa/qa-2-responsive.md section 5): the basic promise at every viewport the
// product supports. At a breakpoint where the current build already keeps it, the spec is a plain `test` (a
// guard against regressions); where it does not, it is tracked with `bug(...)` = test.fixme until Q.10 lands
// (QA2_RUN_FIXME=1 runs them for real). Dialogs have their own per-breakpoint contract in qa2-dialogs.spec.ts.
//
// The contract, at every width and height:
//   1. the page never scrolls sideways and no shell row is wider than the viewport;
//   2. no interactive control sticks out of the viewport without a scroll container (nothing is cut off);
//   3. the command line is fully on screen, at least 120 px wide, and accepts typing;
//   4. the drawable canvas (above the command line) is at least half of the viewport width and height.
import { expect, test } from "@playwright/test";
import {
  BREAKPOINTS,
  bug,
  clippedControls,
  commandInput,
  drawableCanvas,
  insideViewport,
  openAt,
  overflowingRows,
  rectOf,
  type Size,
} from "../../support/qa2.ts";

async function expectContract(page: import("@playwright/test").Page, size: Size): Promise<void> {
  await openAt(page, size);
  expect(await overflowingRows(page), "shell rows wider than the viewport").toEqual([]);
  expect(await clippedControls(page), "controls cut off by the viewport").toEqual([]);
  const input = await rectOf(commandInput(page));
  expect(insideViewport(input, size), "command line fully on screen").toBe(true);
  expect(input.width, "command line width").toBeGreaterThanOrEqual(120);
  await commandInput(page).focus();
  await page.keyboard.type("li");
  await expect(commandInput(page)).toHaveValue("li");
  const drawable = await drawableCanvas(page);
  expect(drawable.height, "drawable canvas height").toBeGreaterThanOrEqual(size.height / 2);
  expect(drawable.width, "drawable canvas width").toBeGreaterThanOrEqual(size.width / 2);
}

for (const bp of BREAKPOINTS) {
  const run = bp.holds ? test : bug;
  run(
    `QA2-BP ${bp.id} (${bp.width}x${bp.height}, ${bp.label}) keeps the basic layout contract`,
    async ({ page }) => {
      await expectContract(page, bp);
    },
  );
}

test.describe("Spanish", () => {
  test.use({ locale: "es-ES" });
  for (const bp of BREAKPOINTS.filter((b) =>
    ["phone", "tablet-portrait", "laptop", "desktop-1080"].includes(b.id),
  )) {
    const run = bp.holds ? test : bug;
    run(
      `QA2-BP ${bp.id} (${bp.width}x${bp.height}) keeps the basic layout contract in Spanish`,
      async ({ page }) => {
        await expectContract(page, bp);
      },
    );
  }
});
