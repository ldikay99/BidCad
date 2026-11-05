// Plotting end to end (P5.7): the Page Setup Manager, the Plot dialog and the Plot Style Tables manager.
// A page is set up (A3 landscape, 1:100) and a drawing is plotted to PDF; the files come from the export worker.
import { readFile } from "node:fs/promises";
import { type Download, expect, type Locator, type Page, test } from "@playwright/test";
import { clickMenu } from "../support/qa1.ts";
import { openWorkbench, typeCommand, waitForEngineReady } from "../support/workbench.ts";

const DIALOG_TIMEOUT_MS = 30_000;
const PLOT_TIMEOUT_MS = 120_000;
/** A3 in PostScript points (1/72 in), landscape. */
const A3_LANDSCAPE = { width: 1190.55, height: 841.89 };

async function dialogNamed(page: Page, name: string | RegExp): Promise<Locator> {
  const dialog = page.getByRole("dialog", { name });
  await expect(dialog).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  return dialog;
}

/** The size of the first page of a PDF, in points. */
function pdfPageSize(pdf: Buffer): { width: number; height: number } {
  const text = pdf.toString("latin1");
  const m = /\/MediaBox\s*\[\s*0\s+0\s+([\d.]+)\s+([\d.]+)\s*\]/.exec(text);
  if (m === null) throw new Error("the PDF has no MediaBox");
  return { width: Number(m[1]), height: Number(m[2]) };
}

async function draw(page: Page): Promise<void> {
  await typeCommand(page, "circle 0,0 25");
  await typeCommand(page, "line 0,0 100,50");
  // LINE asks for a next point: Esc ends it.
  await page.keyboard.press("Escape");
}

/** The pen `name` in the list of the Plot Style Tables dialog. */
const pen = (dialog: Locator, name: string): Locator => dialog.locator(`[role=option][data-pen="${name}"]`);

/** Chooses `option` in the Select named `name` of `scope`. */
async function choose(page: Page, scope: Locator, name: string, option: string | RegExp): Promise<void> {
  await scope.getByRole("combobox", { name, exact: true }).click();
  await page.getByRole("option", { name: option }).click();
}

async function plotToPdf(page: Page, dialog: Locator): Promise<Download> {
  const [download] = await Promise.all([
    page.waitForEvent("download", { timeout: PLOT_TIMEOUT_MS }),
    dialog.getByRole("button", { name: "Plot", exact: true }).click(),
  ]);
  return download;
}

test("a page is set up as A3 landscape at 1:100 and a layout is plotted to PDF", async ({ page }) => {
  test.setTimeout(240_000);
  await openWorkbench(page);
  await draw(page);

  // File > Page Setup Manager…, as the menu does it.
  await clickMenu(page, ["File", "Page Setup Manager..."]);
  const manager = await dialogNamed(page, "Page Setup Manager");
  await expect(manager.getByRole("option", { name: /Layout1/ })).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  await manager.getByRole("option", { name: /Layout1/ }).click();
  await manager.getByRole("button", { name: "Modify…" }).click();

  const form = await dialogNamed(page, "Page Setup: Layout1");
  await choose(page, form, "Paper size", "A3 (297 x 420 mm)");
  await form.getByRole("radio", { name: "Landscape" }).click();
  const scale = form.getByRole("combobox", { name: "Scale (paper : drawing)" });
  await scale.fill("1:100");
  await form.getByRole("button", { name: "OK" }).click();

  // Back in the manager, which reads the layout again.
  const again = await dialogNamed(page, "Page Setup Manager");
  await expect(again.getByRole("option", { name: /Layout1/ })).toContainText("A3 landscape", {
    timeout: DIALOG_TIMEOUT_MS,
  });
  await expect(again.getByRole("option", { name: /Layout1/ })).toContainText("1:100");
  await again.getByRole("button", { name: "Close" }).click();
  await expect(again).toBeHidden();

  // Plot, typed at the command line.
  await typeCommand(page, "plot");
  const plot = await dialogNamed(page, "Plot");
  await choose(page, plot, "Space", "Layout1");
  await expect(plot.getByText(/Page setup: .*A3 landscape · 1:100/)).toBeVisible({
    timeout: DIALOG_TIMEOUT_MS,
  });
  // The preview follows the sheet and is a real picture.
  const thumb = plot.getByRole("img", { name: "Plot preview" });
  await expect(thumb).toBeVisible({ timeout: PLOT_TIMEOUT_MS });
  await expect
    .poll(() => thumb.evaluate((el) => (el as HTMLImageElement).naturalWidth), { timeout: 10_000 })
    .toBeGreaterThan(50);
  const download = await plotToPdf(page, plot);
  expect(download.suggestedFilename()).toMatch(/\.pdf$/);
  const file = await readFile(await download.path());
  expect(file.subarray(0, 5).toString("latin1")).toBe("%PDF-");
  const size = pdfPageSize(file);
  expect(size.width).toBeCloseTo(A3_LANDSCAPE.width, 0);
  expect(size.height).toBeCloseTo(A3_LANDSCAPE.height, 0);
  await download.delete();
  await expect(plot).toBeHidden();
});

test("model space plots at 1:100 on an A3 sheet, with a live preview and a full-size preview", async ({
  page,
}) => {
  test.setTimeout(240_000);
  await openWorkbench(page);
  await draw(page);
  await typeCommand(page, "plot");
  const plot = await dialogNamed(page, "Plot");
  await choose(page, plot, "Paper size", "A3 (297 x 420 mm)");
  await plot.getByRole("radio", { name: "Landscape" }).click();
  await plot.getByRole("combobox", { name: "Scale (paper : drawing)" }).fill("1:100");

  const thumb = plot.getByRole("img", { name: "Plot preview" });
  await expect(thumb).toBeVisible({ timeout: PLOT_TIMEOUT_MS });
  // Preview… shows the sheet at full size; Close comes back to the settings.
  await plot.getByRole("button", { name: "Preview…" }).click();
  const sheet = await dialogNamed(page, "Plot Preview");
  const full = sheet.getByRole("img", { name: "Plot preview, full size" });
  await expect(full).toBeVisible({ timeout: PLOT_TIMEOUT_MS });
  await expect
    .poll(() => full.evaluate((el) => (el as HTMLImageElement).naturalWidth), { timeout: 10_000 })
    .toBeGreaterThan(300);
  await sheet.getByRole("button", { name: "Close" }).click();
  await expect(await dialogNamed(page, "Plot")).toBeVisible();

  const download = await plotToPdf(page, plot);
  const size = pdfPageSize(await readFile(await download.path()));
  expect(size.width).toBeCloseTo(A3_LANDSCAPE.width, 0);
  expect(size.height).toBeCloseTo(A3_LANDSCAPE.height, 0);
  await download.delete();
});

test("a pen of a plot style table is edited through its colour picker and the change stays", async ({
  page,
}) => {
  test.setTimeout(180_000);
  await openWorkbench(page);
  await clickMenu(page, ["File", "Plot Styles..."]);
  const dialog = await dialogNamed(page, "Plot Style Tables");
  await expect(dialog.getByRole("option").first()).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  await choose(page, dialog, "Plot style table", /monochrome\.ctb/);
  await expect(pen(dialog, "Color_1")).toBeVisible();

  // Every swatch opens the picker (R-39); a true colour is one command.
  await dialog
    .getByRole("button", { name: /^Pen color of Color_1/ })
    .last()
    .click();
  const picker = await dialogNamed(page, "Pen color of Color_1");
  await picker.getByRole("tab", { name: "True Color" }).click();
  const hex = picker.getByRole("textbox", { name: "Hex" });
  await hex.fill("336699");
  await hex.press("Enter");
  await expect(dialog.getByText("#336699")).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  // The picker stays open for more adjustments; Esc closes it (the colour is already applied).
  await page.keyboard.press("Escape");
  await expect(picker).toBeHidden();
  await expect(dialog).toBeVisible();

  await choose(page, dialog, "Lineweight", "0.35 mm");
  await expect(pen(dialog, "Color_1")).toContainText("0.35 mm", {
    timeout: DIALOG_TIMEOUT_MS,
  });
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toBeHidden();

  // The drawing kept its own copy of the built-in table.
  await typeCommand(page, "stylesmanager");
  const reopened = await dialogNamed(page, "Plot Style Tables");
  await choose(page, reopened, "Plot style table", /monochrome\.ctb \(in this drawing\)/);
  await expect(pen(reopened, "Color_1")).toContainText("0.35 mm", {
    timeout: DIALOG_TIMEOUT_MS,
  });
});

for (const [width, height] of [
  [360, 740],
  [768, 1024],
  [1440, 900],
] as const) {
  test(`the page setup, plot and plot style dialogs fit a ${width}x${height} screen`, async ({ page }) => {
    test.setTimeout(240_000);
    await page.setViewportSize({ width, height });
    // A phone shows no document tab strip: wait for the engine only.
    await page.goto("/");
    await waitForEngineReady(page);
    for (const [command, name] of [
      ["pagesetup", "Page Setup Manager"],
      ["stylesmanager", "Plot Style Tables"],
      ["plot", "Plot"],
    ] as const) {
      await typeCommand(page, command);
      const dialog = await dialogNamed(page, name);
      await expect
        .poll(async () => {
          const box = await dialog.boundingBox();
          return (
            box !== null &&
            box.x >= 0 &&
            box.y >= 0 &&
            box.x + box.width <= width + 0.5 &&
            box.y + box.height <= height + 0.5
          );
        })
        .toBe(true);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
    }
  });
}
