// Plotting end to end (P5.7): the Page Setup Manager, the Plot dialog and the Plot Style Tables manager.
// A page is set up (A3 landscape, 1:100) and a drawing is plotted to PDF; the files come from the export worker.
import { readFile } from "node:fs/promises";
import { type Download, expect, type Locator, type Page, test } from "@playwright/test";
import { canvas } from "../support/canvas.ts";
import { clickMenu } from "../support/qa1.ts";
import { history, openWorkbench, typeCommand, waitForEngineReady } from "../support/workbench.ts";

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

/** Clicks the canvas at a fraction of its width and height (a window's corners wherever the view is). */
async function clickCanvas(page: Page, fx: number, fy: number): Promise<void> {
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  await page.mouse.move(box.x + box.width * fx, box.y + box.height * fy, { steps: 4 });
  await page.mouse.down();
  await page.mouse.up();
}

/** The rows of a listbox of the Page Setup Manager. */
const rowsOf = (manager: Locator, name: string): Locator =>
  manager.getByRole("listbox", { name }).getByRole("option");

test("a named page setup is saved from one layout and applied to another", async ({ page }) => {
  test.setTimeout(240_000);
  await openWorkbench(page);
  await clickMenu(page, ["File", "Page Setup Manager..."]);
  const manager = await dialogNamed(page, "Page Setup Manager");
  const spaces = rowsOf(manager, "Current page setup of each space");
  await expect(spaces.filter({ hasText: "Layout1" })).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  // Model space has a page setup of its own, listed after the layouts.
  await expect(spaces.filter({ hasText: "Model space" })).toContainText("Extents area");

  // Layout1: A3 landscape, plotted upside-down.
  await spaces.filter({ hasText: "Layout1" }).click();
  await manager.getByRole("button", { name: "Modify…" }).click();
  const form = await dialogNamed(page, "Page Setup: Layout1");
  await choose(page, form, "Paper size", "A3 (297 x 420 mm)");
  await form.getByRole("radio", { name: "Landscape" }).click();
  await form.getByRole("checkbox", { name: "Plot upside-down" }).click();
  await form.getByRole("button", { name: "OK" }).click();

  // Back in the manager: save it under a name.
  const again = await dialogNamed(page, "Page Setup Manager");
  await expect(
    rowsOf(again, "Current page setup of each space").filter({ hasText: "Layout1" }),
  ).toContainText("upside down", { timeout: DIALOG_TIMEOUT_MS });
  await again.getByRole("button", { name: "New…" }).click();
  await again.getByRole("textbox", { name: "Page setup name" }).fill("Check plot");
  await again.getByRole("button", { name: "Save", exact: true }).click();
  const named = rowsOf(again, "Named page setups");
  await expect(named.filter({ hasText: "Check plot" })).toContainText("A3 landscape", {
    timeout: DIALOG_TIMEOUT_MS,
  });

  // Layout2 takes it: its settings and the name it came from.
  const layout2 = rowsOf(again, "Current page setup of each space").filter({ hasText: "Layout2" });
  await layout2.click();
  await named.filter({ hasText: "Check plot" }).click();
  await again.getByRole("button", { name: "Set Current" }).click();
  await expect(layout2).toContainText("Check plot", { timeout: DIALOG_TIMEOUT_MS });
  await expect(layout2).toContainText("A3 landscape");
  await expect(layout2).toContainText("upside down");

  // The name can be changed and the setup deleted; the layouts keep their settings.
  await again.getByRole("button", { name: "Rename…" }).click();
  await again.getByRole("textbox", { name: "Page setup name" }).fill("Final plot");
  await again.getByRole("button", { name: "Save", exact: true }).click();
  await expect(named.filter({ hasText: "Final plot" })).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  await expect(layout2).toContainText("Final plot");
  await again.getByRole("button", { name: "Delete", exact: true }).click();
  await again.getByRole("button", { name: "Delete the Page Setup" }).click();
  await expect(again.getByText(/No named page setups yet/)).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  await expect(layout2).toContainText("A3 landscape");
  await expect(layout2).not.toContainText("Final plot");
});

test("a drawing plots upside-down and by window, and the PDFs differ from the plain plot", async ({
  page,
}) => {
  test.setTimeout(300_000);
  await openWorkbench(page);
  await draw(page);
  await typeCommand(page, "plot");
  const plot = await dialogNamed(page, "Plot");
  const plain = await readFile(await (await plotToPdf(page, plot)).path());
  expect(plain.subarray(0, 5).toString("latin1")).toBe("%PDF-");

  // Upside-down: the same sheet turned half a turn.
  await typeCommand(page, "plot");
  const turned = await dialogNamed(page, "Plot");
  await choose(page, turned, "Upside-down", "Plot upside-down");
  const upsideDown = await readFile(await (await plotToPdf(page, turned)).path());
  expect(upsideDown.subarray(0, 5).toString("latin1")).toBe("%PDF-");
  expect(upsideDown.equals(plain)).toBe(false);
  expect(pdfPageSize(upsideDown)).toEqual(pdfPageSize(plain));

  // A window around the circle only.
  await typeCommand(page, "plot");
  const windowed = await dialogNamed(page, "Plot");
  await windowed.getByRole("radio", { name: "Window" }).click();
  await expect(windowed.getByRole("button", { name: "Plot", exact: true })).toBeDisabled();
  await windowed.getByRole("button", { name: "Pick Window" }).click();
  await expect(page.getByText("Specify the first corner of the window.")).toBeVisible();
  await clickCanvas(page, 0.3, 0.7);
  await expect(page.getByText("Specify the opposite corner.")).toBeVisible();
  await clickCanvas(page, 0.6, 0.4);
  const back = await dialogNamed(page, "Plot");
  await expect(back.getByText(/^-?[\d.]+, -?[\d.]+ — -?[\d.]+, -?[\d.]+$/)).toBeVisible();
  const byWindow = await readFile(await (await plotToPdf(page, back)).path());
  expect(byWindow.equals(plain)).toBe(false);
});

test("a layout is plotted by a window for this plot only; its page setup keeps its own area", async ({
  page,
}) => {
  test.setTimeout(300_000);
  await openWorkbench(page);
  await draw(page);
  await typeCommand(page, "plot");
  const plot = await dialogNamed(page, "Plot");
  await choose(page, plot, "Space", "Layout1");
  await expect(plot.getByText(/Page setup: /)).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  const area = plot.getByRole("radiogroup", { name: "Plot area" });
  await area.getByRole("radio", { name: "Window" }).click();
  await expect(plot.getByRole("button", { name: "Plot", exact: true })).toBeDisabled();
  await plot.getByRole("button", { name: "Pick Window" }).click();
  await expect(page.getByText("Specify the first corner of the window.")).toBeVisible();
  await clickCanvas(page, 0.3, 0.7);
  await expect(page.getByText("Specify the opposite corner.")).toBeVisible();
  await clickCanvas(page, 0.6, 0.4);
  const back = await dialogNamed(page, "Plot");
  await expect(back.getByText(/^-?[\d.]+, -?[\d.]+ — -?[\d.]+, -?[\d.]+$/)).toBeVisible();
  const download = await plotToPdf(page, back);
  expect((await readFile(await download.path())).subarray(0, 5).toString("latin1")).toBe("%PDF-");
  await download.delete();

  // The window was for that plot: the layout's page setup still plots its own area.
  await clickMenu(page, ["File", "Page Setup Manager..."]);
  const manager = await dialogNamed(page, "Page Setup Manager");
  const layout1 = rowsOf(manager, "Current page setup of each space").filter({ hasText: "Layout1" });
  // A layout plotting its whole sheet names no area.
  await expect(layout1).toContainText(/Layout1/, { timeout: DIALOG_TIMEOUT_MS });
  await expect(layout1).not.toContainText(/ area/);
});

/**
 * Stands in for the browser's printing so a test can see what was asked of it without a printer: the page
 * says it has a PDF viewer (or not), records the frames the print makes and the tabs it opens.
 */
async function spyOnPrinting(page: Page, pdfViewer: boolean): Promise<void> {
  await page.addInitScript((viewer: boolean) => {
    Object.defineProperty(Navigator.prototype, "pdfViewerEnabled", { get: () => viewer, configurable: true });
    const record = { tabs: [] as string[], frames: [] as string[] };
    (window as unknown as { __print: typeof record }).__print = record;
    window.open = ((url?: string | URL) => {
      if (url !== undefined && String(url) !== "") record.tabs.push(String(url));
      return {
        location: {
          set href(value: string) {
            record.tabs.push(value);
          },
        },
        close() {},
      };
    }) as unknown as typeof window.open;
    new MutationObserver((changes) => {
      for (const change of changes) {
        for (const node of change.addedNodes) {
          if (node instanceof HTMLIFrameElement && node.hasAttribute("data-print-frame"))
            record.frames.push(node.src);
        }
      }
    }).observe(document, { childList: true, subtree: true });
  }, pdfViewer);
}

/** What the page recorded of the print so far. */
const printed = (page: Page) =>
  page.evaluate(() => (window as unknown as { __print: { tabs: string[]; frames: string[] } }).__print);

/** The blob behind a print URL: its first bytes and the size of its first page. */
async function printedPdf(page: Page, url: string) {
  return await page.evaluate(async (u) => {
    const blob = await (await fetch(u)).blob();
    const text = await blob.text();
    const media = /\/MediaBox\s*\[\s*0\s+0\s+([\d.]+)\s+([\d.]+)\s*\]/.exec(text);
    return {
      type: blob.type,
      head: text.slice(0, 5),
      size: blob.size,
      width: media === null ? 0 : Number(media[1]),
      height: media === null ? 0 : Number(media[2]),
    };
  }, url);
}

test("Print… makes a print-ready PDF and opens a tab to print it where the browser has no PDF viewer", async ({
  page,
}) => {
  test.setTimeout(240_000);
  await spyOnPrinting(page, false);
  await openWorkbench(page);
  await draw(page);
  await typeCommand(page, "plot");
  const plot = await dialogNamed(page, "Plot");
  await choose(page, plot, "Paper size", "A3 (297 x 420 mm)");
  await plot.getByRole("radio", { name: "Landscape" }).click();
  await plot.getByRole("button", { name: "Print…" }).click();
  await expect(plot).toBeHidden({ timeout: PLOT_TIMEOUT_MS });
  await expect(history(page)).toContainText("in a new tab: print it from there");
  const record = await printed(page);
  expect(record.frames).toEqual([]);
  expect(record.tabs).toHaveLength(1);
  const pdf = await printedPdf(page, record.tabs[0] ?? "");
  expect(pdf).toMatchObject({ type: "application/pdf", head: "%PDF-" });
  expect(pdf.size).toBeGreaterThan(200);
  // Printed at 100 % on the paper of its own size: A3 landscape.
  expect(pdf.width).toBeCloseTo(A3_LANDSCAPE.width, 0);
  expect(pdf.height).toBeCloseTo(A3_LANDSCAPE.height, 0);
});

test("Print… asks the browser's PDF frame to print where there is a viewer, and falls back to a tab when the frame cannot", async ({
  page,
  browserName,
}) => {
  test.setTimeout(240_000);
  await spyOnPrinting(page, true);
  await openWorkbench(page);
  await draw(page);
  await typeCommand(page, "plot");
  const plot = await dialogNamed(page, "Plot");
  await plot.getByRole("button", { name: "Print…" }).click();
  if (browserName === "webkit") {
    // WebKit cannot print a PDF from a frame: the tab is opened in the click itself, so no frame is used.
    await expect.poll(async () => (await printed(page)).tabs.length, { timeout: PLOT_TIMEOUT_MS }).toBe(1);
    expect((await printed(page)).frames).toEqual([]);
    return;
  }
  // A hidden same-origin frame holds the PDF.
  await expect.poll(async () => (await printed(page)).frames.length, { timeout: PLOT_TIMEOUT_MS }).toBe(1);
  const record = await printed(page);
  expect(record.frames[0]).toMatch(/^blob:/);
  // The headless browser has no viewer to show it: the print goes to a tab, with the same PDF.
  await expect(plot).toBeHidden({ timeout: PLOT_TIMEOUT_MS });
  await expect(history(page)).toContainText(/Sent .*to the print dialog|in a new tab/);
  const after = await printed(page);
  if (after.tabs.length > 0) {
    expect((await printedPdf(page, after.tabs[0] ?? "")).head).toBe("%PDF-");
  }
});

test("a plot style table is assigned to a layout, copied and renamed, and an index colour's pen is found", async ({
  page,
}) => {
  test.setTimeout(240_000);
  await openWorkbench(page);
  await clickMenu(page, ["File", "Plot Styles..."]);
  const dialog = await dialogNamed(page, "Plot Style Tables");
  await expect(dialog.getByRole("option").first()).toBeVisible({ timeout: DIALOG_TIMEOUT_MS });
  await choose(page, dialog, "Plot style table", /monochrome\.ctb/);

  // Layout1 plots with the table.
  await choose(page, dialog, "Layout1", /^monochrome\.ctb/);
  await expect(dialog.getByText("Layout1 plots with monochrome.ctb.")).toBeVisible({
    timeout: DIALOG_TIMEOUT_MS,
  });

  // A copy belongs to the drawing and can be renamed.
  await dialog.getByRole("button", { name: "Copy…" }).click();
  await dialog.getByRole("textbox", { name: "New name" }).fill("site pens");
  await dialog.getByRole("button", { name: "Copy", exact: true }).click();
  await expect(dialog.getByRole("combobox", { name: "Plot style table" })).toContainText("site pens.ctb", {
    timeout: DIALOG_TIMEOUT_MS,
  });
  await dialog.getByRole("button", { name: "Rename…" }).click();
  await dialog.getByRole("textbox", { name: "New name" }).fill("shop pens");
  await dialog.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(dialog.getByRole("combobox", { name: "Plot style table" })).toContainText("shop pens.ctb", {
    timeout: DIALOG_TIMEOUT_MS,
  });

  // The pen of index colour 7.
  await dialog.getByRole("textbox", { name: "Go to index color (1-255)" }).fill("7");
  await dialog.getByRole("button", { name: "Go", exact: true }).click();
  await expect(pen(dialog, "Color_7")).toHaveAttribute("aria-selected", "true");

  // The drawing's mode.
  const mode = dialog.getByRole("radiogroup", { name: "Plot style mode" });
  await mode.getByRole("radio", { name: "Named (.stb)" }).click();
  await expect(mode.getByRole("radio", { name: "Named (.stb)" })).toBeChecked({ timeout: DIALOG_TIMEOUT_MS });
});

/** The dialog sits inside the screen. */
async function fits(dialog: Locator, width: number, height: number): Promise<void> {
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
}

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
      await fits(dialog, width, height);
      if (command === "pagesetup") {
        // The form of model space (the tallest: plot area, scale, plot style table) fits too.
        await rowsOf(dialog, "Current page setup of each space")
          .filter({ hasText: "Model space" })
          .click({ timeout: DIALOG_TIMEOUT_MS });
        await dialog.getByRole("button", { name: "Modify…" }).click();
        const form = await dialogNamed(page, "Page Setup: Model space");
        await fits(form, width, height);
        // Closing the form comes back to the manager, which closes in turn.
        await page.keyboard.press("Escape");
        await expect(form).toBeHidden();
        await dialogNamed(page, name);
        await page.keyboard.press("Escape");
        await expect(dialog).toBeHidden();
        continue;
      }
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
    }
  });
}
