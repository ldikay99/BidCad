// Workbench UX fixes of the QA-1 audit (Q.2) and the New Drawing follow-ups (Q.12), checked at the three screens
// the product must serve: a phone (360x740), a tablet (768x1024) and a desktop (1440x900).
import { expect, type Locator, type Page, test } from "@playwright/test";
import { clickMenu, propertiesPalette } from "../../support/qa1.ts";
import {
  closeDialogs,
  dialogProblems,
  dialogReady,
  insideViewport,
  openAt,
  reachable,
  rectOf,
  resizeTo,
  type Size,
  viewportOf,
} from "../../support/qa2.ts";
import { typeCommand } from "../../support/workbench.ts";

const PHONE = { width: 360, height: 740 };
const TABLET = { width: 768, height: 1024 };
const DESKTOP = { width: 1440, height: 900 };

const layerRow = (page: Page, name: string): Locator => page.locator(`[role="row"][data-layer="${name}"]`);
const tabs = (page: Page) => page.getByRole("tablist", { name: "Open drawings" }).getByRole("tab");

/** The cells of a row whose text is cut off by their own box. */
async function clippedCells(row: Locator): Promise<Array<string | null>> {
  return await row
    .locator('[role="gridcell"]')
    .evaluateAll((cells) =>
      cells
        .filter((c) => (c.textContent ?? "").trim() !== "" && c.scrollWidth > c.clientWidth)
        .map((c) => c.textContent),
    );
}

for (const size of [PHONE, TABLET, DESKTOP]) {
  test(`QA1-010 the Layers palette is readable and reachable at ${size.width}x${size.height}`, async ({
    page,
  }) => {
    await openAt(page, size);
    const grid = page.getByRole("grid", { name: /^Layers$/ });
    expect(await reachable(page, grid, /^(palettes?|layers|panels?)$/i)).toBeNull();
    const row = layerRow(page, "0");
    await expect(row).toBeVisible();
    expect(insideViewport(await rectOf(grid), viewportOf(page))).toBe(true);
    expect(await clippedCells(row)).toEqual([]);
    if (size === DESKTOP) {
      // The default dock has room for the linetype and the lineweight, whole.
      await expect(row).toContainText("Continuous");
      await expect(grid.getByRole("columnheader", { name: "Linetype" })).toBeVisible();
      await expect(grid.getByRole("columnheader", { name: "Lineweight" })).toBeVisible();
    }
  });
}

test("QA1-021 the tool-set tabs stay on one row at the default width", async ({ page }) => {
  await openAt(page, DESKTOP);
  const strip = page.getByRole("tablist", { name: "Tool set" });
  const tops = await strip
    .getByRole("tab")
    .evaluateAll((all) => all.map((t) => Math.round(t.getBoundingClientRect().top)));
  expect(new Set(tops).size).toBe(1);
  expect(await strip.evaluate((el) => el.getBoundingClientRect().height)).toBeLessThan(60);
});

test("QA1-028 what is typed right after New layer names the layer, not the command line", async ({
  page,
}) => {
  await openAt(page, DESKTOP);
  await page.getByRole("button", { name: "New layer" }).first().click();
  await page.keyboard.type("Walls1", { delay: 0 });
  await page.keyboard.press("Enter");
  await expect(layerRow(page, "Walls1")).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Command line" })).toHaveValue("");
});

test("QA1-029 the page title names the drawing and marks unsaved changes", async ({ page }) => {
  await openAt(page, DESKTOP);
  await expect(page).toHaveTitle("Drawing1 – BidCad");
  await typeCommand(page, "line 0,0 5,5");
  await expect(page).toHaveTitle("* Drawing1 – BidCad");
  await clickMenu(page, ["File", "New Drawing (Metric)"]);
  await expect(page).toHaveTitle("Drawing2 – BidCad");
});

test("Q.12 Alt+N makes a drawing at once with no dialog, in the region's units", async ({ page }) => {
  await openAt(page, DESKTOP);
  await expect(tabs(page)).toHaveCount(1);
  await page.getByRole("tablist", { name: /Tool set/ }).focus();
  await page.keyboard.press("Alt+n");
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  // The test browser is en-US: inches, like the first drawing.
  await expect(propertiesPalette(page)).toContainText("Inches");
});

test("Q.12 File > New Drawing... asks for units, scale and paper and makes that drawing", async ({
  page,
}) => {
  await openAt(page, DESKTOP);
  await clickMenu(page, ["File", "New Drawing..."]);
  const dialog = await dialogReady(page, "New Drawing");
  await dialog.getByRole("radio", { name: "Metric (millimeters)" }).click();
  await dialog.getByRole("combobox", { name: "Drawing scale" }).click();
  await page.getByRole("option", { name: "1:50", exact: true }).click();
  await dialog.getByRole("combobox", { name: "Paper size" }).click();
  await page.getByRole("option", { name: /^A3/ }).click();
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
  await expect(tabs(page)).toHaveCount(2);
  await expect(propertiesPalette(page)).toContainText("Millimeters");
});

for (const size of [PHONE, TABLET, DESKTOP]) {
  test(`Q.12 the New Drawing dialog fits ${size.width}x${size.height}`, async ({ page }) => {
    await openAt(page, DESKTOP);
    await clickMenu(page, ["File", "New Drawing..."]);
    await dialogReady(page, "New Drawing");
    await resizeTo(page, size as Size);
    expect(await dialogProblems(page)).toEqual([]);
    await closeDialogs(page);
  });
}

test("QA1-014 an empty drawing file is explained at a phone width without leaving the screen", async ({
  page,
}) => {
  await openAt(page, PHONE);
  await page.getByTestId("file-input").setInputFiles({
    name: "empty.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(""),
  });
  const notice = page.getByRole("alert");
  await expect(notice).toContainText("it is empty");
  expect(insideViewport(await rectOf(notice), PHONE)).toBe(true);
});
