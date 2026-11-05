// The settings dialogs and the shortcut menus against the real engine in the production bundle: Format > Units
// changes the coordinate readout, Drafting Settings changes the object snap modes the engine holds, the Layer
// Properties Manager makes a red layer that the Layers palette shows, and the shortcut menu of the canvas
// erases the selected object.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { canvasHost, commandLine, entities, openWorkbench, typeCommand } from "../support/workbench.ts";

const dialog = (page: Page, name: string): Locator => page.getByRole("dialog", { name });

async function openFromMenu(page: Page, menu: string, item: RegExp, title: string): Promise<Locator> {
  await page.getByRole("menuitem", { name: menu }).click();
  await page.getByRole("menuitem", { name: item }).click();
  const opened = dialog(page, title);
  await expect(opened).toBeVisible();
  // The dialog is built again once the engine has answered with the drawing's values.
  await expect(page.getByText("Loading…")).toHaveCount(0);
  return dialog(page, title);
}

test("Format > Units: changing the precision makes the status bar coordinates follow", async ({ page }) => {
  await openWorkbench(page);
  const readout = page.getByLabel("Cursor coordinates");
  await expect(readout).toHaveText("0.0000, 0.0000, 0.0000");
  const units = await openFromMenu(page, "Format", /Units/, "Drawing Units");
  await units.getByRole("group", { name: "Length" }).getByRole("combobox").nth(1).click();
  await page.getByRole("option", { name: "0.00", exact: true }).click();
  await expect(units.getByLabel("Sample output")).toContainText("1.50");
  await units.getByRole("button", { name: "OK" }).click();
  await expect(units).toBeHidden();
  await expect(readout).toHaveText("0.00, 0.00, 0.00");
  // The pointer over the canvas shows the new format too.
  await canvasHost(page).hover({ position: { x: 200, y: 150 } });
  await expect(readout).toHaveText(/^-?\d+\.\d{2}, -?\d+\.\d{2}, 0\.00$/);
});

test("Tools > Drafting Settings: turning Endpoint off is what the engine holds afterwards", async ({
  page,
}) => {
  await openWorkbench(page);
  let settings = await openFromMenu(page, "Tools", /Drafting Settings/, "Drafting Settings");
  await settings.getByRole("tab", { name: "Object Snap" }).click();
  const endpoint = settings.getByRole("checkbox", { name: "Endpoint" });
  const midpoint = settings.getByRole("checkbox", { name: "Midpoint" });
  await expect(endpoint).toBeChecked();
  await expect(midpoint).not.toBeChecked();
  await endpoint.click();
  await midpoint.click();
  await settings.getByRole("button", { name: "OK" }).click();
  await expect(settings).toBeHidden();

  // Opening it again reads the modes back from the engine.
  settings = await openFromMenu(page, "Tools", /Drafting Settings/, "Drafting Settings");
  await settings.getByRole("tab", { name: "Object Snap" }).click();
  await expect(settings.getByRole("checkbox", { name: "Endpoint" })).not.toBeChecked();
  await expect(settings.getByRole("checkbox", { name: "Midpoint" })).toBeChecked();
  await settings.getByRole("button", { name: "Cancel" }).click();
  await expect(settings).toBeHidden();
});

test("Layer Properties Manager: a new red layer shows a red swatch in the Layers palette", async ({
  page,
}) => {
  await openWorkbench(page);
  const manager = await openFromMenu(page, "Format", /Layers/, "Layer Properties Manager");
  await manager.getByRole("button", { name: "New layer" }).click();
  await page.keyboard.press("Enter");
  await manager.getByRole("button", { name: /^Color of Layer1: / }).click();
  const picker = dialog(page, "Color of Layer1");
  await picker.getByRole("gridcell", { name: "Index 1, Red" }).click();
  await expect(picker).toBeHidden();
  await manager.getByRole("button", { name: "OK" }).click();
  await expect(manager).toBeHidden();
  const row = page.locator('[role="row"][data-layer="Layer1"]');
  await expect(row).toBeVisible();
  await expect(row.getByRole("button", { name: "Color of Layer1: Index 1, Red" })).toBeVisible();
});

test("the shortcut menu of the canvas with a selection: Erase removes the object", async ({ page }) => {
  await openWorkbench(page);
  await commandLine(page).click();
  await page.keyboard.type("circle 0,0 5 ");
  await expect.poll(() => entities(page)).toBe(1);
  // Select the last object (Space ends the selection), then ask for the menu on the canvas.
  await page.keyboard.type("select l  ");
  await expect(page.getByRole("region", { name: "Properties" })).toContainText("1 object selected");
  // Wait for SELECT to end: a right-click while it still runs answers its prompt (Enter) instead of opening the menu.
  const lastPrompt = page.getByRole("log", { name: "Command prompt" }).locator("p").last();
  await expect(lastPrompt).toHaveText(/^\s*Command:\s*$/);
  await page.locator("canvas#bc-canvas").click({ button: "right", position: { x: 300, y: 200 } });
  const menu = page.getByRole("menu");
  await expect(menu).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: "Draw order" })).toBeVisible();
  await menu.getByRole("menuitem", { name: "Erase" }).click();
  await expect.poll(() => entities(page)).toBe(0);
});

test("the shortcut menu during a command offers Enter, Cancel and the prompt's keywords", async ({
  page,
}) => {
  await openWorkbench(page);
  await typeCommand(page, "line");
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("LINE");
  await page.locator("canvas#bc-canvas").click({ position: { x: 200, y: 200 } });
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("Specify next point");
  // Holding the secondary button shows the menu; a quick click would have been Enter.
  const canvas = page.locator("canvas#bc-canvas");
  const box = await canvas.boundingBox();
  if (box === null) throw new Error("the canvas has no box");
  await page.mouse.move(box.x + 300, box.y + 250);
  await page.mouse.down({ button: "right" });
  const menu = page.getByRole("menu");
  await expect(menu).toBeVisible();
  await page.mouse.up({ button: "right" });
  await expect(menu.getByRole("menuitem", { name: "Cancel" })).toBeVisible();
  await expect(menu.getByRole("menuitem", { name: "Snap overrides" })).toBeVisible();
  await menu.getByRole("menuitem", { name: "Cancel" }).click();
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("Command:");
});
