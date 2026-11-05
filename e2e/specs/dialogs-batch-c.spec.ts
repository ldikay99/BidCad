// The batch C dialogs against the real engine in the production bundle: the Parameters Manager, the constraint
// settings and list, QuickCalc, the External References palette, the View Manager and the Viewports dialog.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { canvas, clickAt, screenPoint } from "../support/canvas.ts";
import { clickMenu, dialogReady } from "../support/qa1.ts";
import { entities, openWorkbench, typeCommand } from "../support/workbench.ts";

async function open(page: Page, path: readonly string[], title: string): Promise<Locator> {
  await clickMenu(page, path);
  return dialogReady(page, title);
}

/** A reference drawing: one line (0,0)-(40,0) and one circle. */
const SITE_DXF = [
  "0",
  "SECTION",
  "2",
  "ENTITIES",
  "0",
  "LINE",
  "8",
  "0",
  "10",
  "0.0",
  "20",
  "0.0",
  "30",
  "0.0",
  "11",
  "40.0",
  "21",
  "0.0",
  "31",
  "0.0",
  "0",
  "CIRCLE",
  "8",
  "0",
  "10",
  "20.0",
  "20",
  "10.0",
  "30",
  "0.0",
  "40",
  "5.0",
  "0",
  "ENDSEC",
  "0",
  "EOF",
  "",
].join("\n");

test("Parameters Manager: names and expressions the engine evaluates, rename, change and delete", async ({
  page,
}) => {
  await openWorkbench(page);
  let dialog = await open(page, ["Tools", "Parametric", "Parameters Manager"], "Parameters Manager");
  await expect(dialog).toContainText("No parameters yet");

  await dialog.getByRole("button", { name: "New parameter" }).click();
  await dialog.getByRole("textbox", { name: "Name of New parameter" }).fill("width");
  await dialog.getByRole("textbox", { name: "Expression of width" }).fill("10");
  await dialog.getByRole("button", { name: "New parameter" }).click();
  await dialog.getByRole("textbox", { name: "Name of New parameter" }).fill("depth");
  await dialog.getByRole("textbox", { name: "Expression of depth" }).fill("width*2");
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();

  // The engine evaluated the expressions.
  dialog = await open(page, ["Tools", "Parametric", "Parameters Manager"], "Parameters Manager");
  await expect(dialog.getByLabel("Value of width")).toHaveText("10");
  await expect(dialog.getByLabel("Value of depth")).toHaveText("20");

  // An expression that does not evaluate is refused by the engine and shown; the dialog stays open.
  await dialog.getByRole("textbox", { name: "Expression of depth" }).fill("nope*2");
  await dialog.getByRole("button", { name: "Apply" }).click();
  await expect(dialog.getByRole("alert")).toBeVisible();
  await expect(dialog).toBeVisible();

  // A change and a rename: the engine rewrites the expressions that use the name.
  await dialog.getByRole("textbox", { name: "Expression of depth" }).fill("w*3");
  await dialog.getByRole("textbox", { name: "Name of width" }).fill("w");
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
  dialog = await open(page, ["Tools", "Parametric", "Parameters Manager"], "Parameters Manager");
  await expect(dialog.getByRole("textbox", { name: "Expression of depth" })).toHaveValue("w*3");
  await expect(dialog.getByLabel("Value of depth")).toHaveText("30");

  // Deleting a parameter another one uses is refused by the engine, and said so.
  await dialog.getByRole("button", { name: "Delete w", exact: true }).click();
  await dialog.getByRole("button", { name: "Apply" }).click();
  await expect(dialog.getByRole("alert")).toBeVisible();
  await expect(dialog.getByRole("alert")).toContainText("depth");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toBeHidden();
});

test("Constraint Settings: options are kept, and AutoConstrain adds a constraint that the list shows and removes", async ({
  page,
}) => {
  await openWorkbench(page);
  await typeCommand(page, "line 0,0 100,0.5");
  await expect.poll(() => entities(page)).toBe(1);
  await canvas(page).focus();
  await page.keyboard.press("Control+A");

  let dialog = await open(page, ["Tools", "Parametric", "Constraint Settings"], "Constraint Settings");
  await dialog.getByRole("checkbox", { name: "Infer constraints while drawing" }).click();
  await dialog.getByRole("textbox", { name: "Angle tolerance (degrees)" }).fill("2");
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
  dialog = await open(page, ["Tools", "Parametric", "Constraint Settings"], "Constraint Settings");
  await expect(dialog.getByRole("checkbox", { name: "Infer constraints while drawing" })).toBeChecked();
  await expect(dialog.getByRole("textbox", { name: "Angle tolerance (degrees)" })).toHaveValue("2");

  await dialog.getByRole("tab", { name: "Constraints" }).click();
  await expect(dialog.getByText("No constraints here.")).toBeVisible();
  await dialog.getByRole("button", { name: "AutoConstrain selection" }).click();
  const table = dialog.getByRole("table", { name: "Constraints" });
  await expect(table.getByRole("row")).toHaveCount(2);
  await expect(table).toContainText("Horizontal");
  await table.getByRole("button", { name: /^Delete the Horizontal constraint/ }).click();
  await expect(dialog.getByText("No constraints here.")).toBeVisible();
});

test("QuickCalc: arithmetic, geometry functions, unit conversion, a value from the drawing, the command line", async ({
  page,
}) => {
  await openWorkbench(page);
  const dialog = await open(page, ["Tools", "Inquiry", "QuickCalc"], "QuickCalc");
  const expression = dialog.getByRole("textbox", { name: "Expression" });
  const result = dialog.getByLabel("Result", { exact: true });

  // Enter calculates and never closes the dialog.
  await expression.fill("(3+4)*2^2");
  await expression.press("Enter");
  await expect(result).toHaveText("28");
  await expect(dialog).toBeVisible();
  await expression.fill("dist([0,0],[3,4])");
  await expression.press("Enter");
  await expect(result).toHaveText("5");
  // The keypad and `ans`.
  await expression.fill("");
  await dialog.getByRole("button", { name: "Last result" }).click();
  await dialog.getByRole("button", { name: "Multiply" }).click();
  await dialog.getByRole("button", { name: "2", exact: true }).click();
  await dialog.getByRole("button", { name: "Calculate" }).click();
  await expect(result).toHaveText("10");
  await expect(dialog.getByRole("list", { name: "History" })).toContainText("ans*2 = 10");
  await expression.fill("sqrt(");
  await expression.press("Enter");
  await expect(result).not.toHaveText("10");

  // Units: the engine converts.
  await dialog.getByRole("tab", { name: "Units" }).click();
  await dialog.getByRole("textbox", { name: "Value" }).fill("2");
  await dialog.getByRole("combobox", { name: "From" }).click();
  await page.getByRole("option", { name: "in", exact: true }).click();
  await dialog.getByRole("combobox", { name: "To" }).click();
  await page.getByRole("option", { name: "mm", exact: true }).click();
  await expect(dialog.getByLabel("Converted value")).toHaveText("50.8");

  // A distance picked on the drawing goes into the expression (the view first shows the points).
  await dialog.getByRole("button", { name: "Close" }).click();
  await typeCommand(page, "zoom w -10,-10 60,60");
  await open(page, ["Tools", "Inquiry", "QuickCalc"], "QuickCalc");
  await dialog.getByRole("tab", { name: "From the drawing" }).click();
  await dialog.getByRole("button", { name: "Distance between two points" }).click();
  const bar = page.getByRole("region", { name: "Pick in the drawing" });
  await expect(bar).toBeVisible();
  await expect(dialog).toBeHidden();
  const a = await screenPoint(page, 0, 0);
  const b = await screenPoint(page, 30, 40);
  await clickAt(page, 0, 0);
  await expect(bar).toContainText("Pick the second point");
  await clickAt(page, 30, 40);
  await expect(dialog).toBeVisible();
  const picked = Number(await dialog.getByRole("textbox", { name: "Expression" }).inputValue());
  expect(picked).toBeGreaterThan(49);
  expect(picked).toBeLessThan(51);
  expect(Math.hypot(b.x - a.x, b.y - a.y)).toBeGreaterThan(0);

  // The result goes to the command line.
  await dialog.getByRole("button", { name: "Send to command line" }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("textbox", { name: "Command line" })).toHaveValue(/^(49|50)(\.\d+)?$/);
});

test("External References: attach a file, reload, unload, change type, detach and bind", async ({ page }) => {
  await openWorkbench(page);
  let dialog = await open(page, ["Window", "Reference Manager"], "External References");
  await expect(dialog).toContainText("No references are attached");

  await dialog.getByRole("tab", { name: "Attach" }).click();
  await dialog.getByLabel("Reference file").setInputFiles({
    name: "site.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(SITE_DXF),
  });
  await expect(dialog.getByRole("textbox", { name: "Name" })).toHaveValue("site");
  await dialog.getByRole("textbox", { name: "X" }).fill("100");
  await dialog.getByRole("button", { name: "Attach reference" }).click();

  // The list shows it, loaded.
  await expect(dialog.getByRole("tab", { name: "References" })).toHaveAttribute("aria-selected", "true");
  const row = dialog.getByRole("radiogroup", { name: "Attached references" });
  await expect(row).toContainText("site");
  await expect(row).toContainText("Loaded");
  await expect(dialog).toContainText("site was attached.");
  await expect.poll(() => entities(page)).toBe(1);

  await dialog.getByRole("button", { name: "Unload" }).click();
  await expect(row).toContainText("Unloaded");
  await dialog.getByRole("button", { name: "Reload" }).click();
  await expect(row).toContainText("Loaded");
  await dialog.getByRole("button", { name: "Make it an overlay" }).click();
  await expect(row).toContainText("Overlay");

  // Detach removes it and what refers to it.
  await dialog.getByRole("button", { name: "Detach" }).click();
  await expect(dialog).toContainText("No references are attached");
  await expect.poll(() => entities(page)).toBe(0);

  // Attached again and bound: it stays as a block of this drawing, no longer a reference.
  await dialog.getByRole("tab", { name: "Attach" }).click();
  await dialog.getByLabel("Reference file").setInputFiles({
    name: "site.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(SITE_DXF),
  });
  await dialog.getByRole("button", { name: "Attach reference" }).click();
  await expect(row).toContainText("site");
  await dialog.getByRole("button", { name: "Bind", exact: true }).click();
  await expect(dialog).toContainText("No references are attached");
  await expect.poll(() => entities(page)).toBe(1);

  // Closed and opened again, the palette reads the engine, not a copy.
  await dialog.getByRole("button", { name: "Close" }).click();
  dialog = await open(page, ["Window", "Reference Manager"], "External References");
  await expect(dialog).toContainText("No references are attached");
});

test("View Manager: save, rename, restore and delete a named view", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "rectang 0,0 100,60");
  await expect.poll(() => entities(page)).toBe(1);
  await typeCommand(page, "zoom w -10,-10 110,70");
  const overlays = page.getByTestId("canvas-overlays");
  const first = await overlays.getAttribute("data-view");

  let dialog = await open(page, ["View", "Named Views..."], "View Manager");
  await expect(dialog).toContainText("No named views yet");
  await dialog.getByRole("textbox", { name: "Name", exact: true }).fill("Whole");
  await dialog.getByRole("button", { name: "Save the current view" }).click();
  const list = dialog.getByRole("radiogroup", { name: "Named views" });
  await expect(list).toContainText("Whole");
  await expect(dialog.getByLabel("Properties of Whole")).toContainText("Model space");

  // A window picked on the drawing.
  await dialog.getByRole("textbox", { name: "Name", exact: true }).fill("Corner");
  await dialog.getByRole("button", { name: "Save a window…" }).click();
  const bar = page.getByRole("region", { name: "Pick in the drawing" });
  await expect(bar).toBeVisible();
  await clickAt(page, 0, 0);
  await clickAt(page, 30, 20);
  await expect(dialog).toBeVisible();
  await expect(list).toContainText("Corner");

  await dialog.getByRole("textbox", { name: "New name" }).fill("Corner A");
  await dialog.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(list).toContainText("Corner A");

  // Restoring shows the view and closes the dialog.
  await dialog.getByRole("radio", { name: "Corner A" }).click();
  await dialog.getByRole("button", { name: "Restore" }).click();
  await expect(dialog).toBeHidden();
  await expect(overlays).not.toHaveAttribute("data-view", first ?? "");

  dialog = await open(page, ["View", "Named Views..."], "View Manager");
  await dialog.getByRole("radio", { name: "Corner A" }).click();
  await dialog.getByRole("button", { name: "Delete", exact: true }).click();
  await expect(dialog.getByRole("radiogroup", { name: "Named views" })).not.toContainText("Corner A");
  await expect(dialog.getByRole("radiogroup", { name: "Named views" })).toContainText("Whole");
});

test("Viewports: arrange the Model tab, keep, restore and delete a named configuration", async ({ page }) => {
  await openWorkbench(page);
  let dialog = await open(page, ["View", "Viewports", "New Viewports..."], "Viewports");
  await expect(dialog).toContainText("The Model tab shows 1 viewport.");
  await dialog.getByRole("radio", { name: "Two, side by side" }).click();
  await dialog.getByRole("button", { name: "Create viewports" }).click();
  await expect(dialog).toBeHidden();

  dialog = await open(page, ["View", "Viewports", "New Viewports..."], "Viewports");
  await expect(dialog).toContainText("The Model tab shows 2 viewports.");
  await dialog.getByRole("tab", { name: "Named viewports" }).click();
  await expect(dialog).toContainText("No named configurations yet");
  await dialog.getByRole("textbox", { name: "Name" }).fill("Pair");
  await dialog.getByRole("button", { name: "Save", exact: true }).click();
  const list = dialog.getByRole("radiogroup", { name: "Named configurations" });
  await expect(list).toContainText("Pair");
  await expect(list).toContainText("2 viewports");

  // Back to one viewport, then restore the saved pair.
  await dialog.getByRole("tab", { name: "New viewports" }).click();
  await dialog.getByRole("radio", { name: "Single" }).click();
  await dialog.getByRole("button", { name: "Create viewports" }).click();
  await expect(dialog).toBeHidden();
  dialog = await open(page, ["View", "Viewports", "New Viewports..."], "Viewports");
  await expect(dialog).toContainText("The Model tab shows 1 viewport.");
  await dialog.getByRole("tab", { name: "Named viewports" }).click();
  await dialog.getByRole("button", { name: "Restore" }).click();
  await expect(dialog).toBeHidden();
  dialog = await open(page, ["View", "Viewports", "New Viewports..."], "Viewports");
  await expect(dialog).toContainText("The Model tab shows 2 viewports.");
  await dialog.getByRole("tab", { name: "Named viewports" }).click();
  await dialog.getByRole("button", { name: "Delete" }).click();
  await expect(dialog).toContainText("No named configurations yet");
});

test("typed commands open the dialogs, and every one fits a phone, a tablet and a laptop", async ({
  page,
}) => {
  await openWorkbench(page);
  const typed: ReadonlyArray<{ command: string; title: string }> = [
    { command: "parameters", title: "Parameters Manager" },
    { command: "constraintsettings", title: "Constraint Settings" },
    { command: "qc", title: "QuickCalc" },
    { command: "xr", title: "External References" },
    { command: "view", title: "View Manager" },
    { command: "vports", title: "Viewports" },
  ];
  for (const size of [
    { width: 360, height: 740 },
    { width: 768, height: 1024 },
    { width: 1440, height: 900 },
  ]) {
    await page.setViewportSize(size);
    for (const { command, title } of typed) {
      await typeCommand(page, command);
      const dialog = await dialogReady(page, title);
      // On a phone the sheet slides up from below the screen: measure once it has arrived.
      await expect
        .poll(async () => {
          const b = await dialog.boundingBox();
          return b === null ? Number.POSITIVE_INFINITY : b.y + b.height;
        })
        .toBeLessThanOrEqual(size.height + 1);
      const box = await dialog.boundingBox();
      expect(box, `${title} at ${size.width}`).not.toBeNull();
      if (box !== null) {
        expect(box.x).toBeGreaterThanOrEqual(-1);
        expect(box.y).toBeGreaterThanOrEqual(-1);
        expect(box.x + box.width).toBeLessThanOrEqual(size.width + 1);
        expect(box.y + box.height).toBeLessThanOrEqual(size.height + 1);
      }
      // Nothing scrolls the page sideways.
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1)).toBe(
        true,
      );
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);
    }
  }
});
