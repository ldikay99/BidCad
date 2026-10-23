// The Layer Properties Manager and the Help menu against the real engine in the production bundle: the
// manager sends everything it changed as ONE layer.apply call, so one undo takes two edited layers back;
// Help > About BidCad shows the product and version the engine reports; the Command Reference lists the
// registry, starts a command, and opens with F1; Keyboard Shortcuts opens its dialog; the Text Style dialog
// offers the fonts the engine lists.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { canvas } from "../support/canvas.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

const dialog = (page: Page, name: string): Locator => page.getByRole("dialog", { name });
const layerRow = (scope: Locator | Page, name: string): Locator =>
  scope.locator(`[role="row"][data-layer="${name}"]`);

async function openFromMenu(page: Page, path: readonly string[], title: string): Promise<Locator> {
  const [menu, ...items] = path;
  if (menu === undefined) throw new Error("empty menu path");
  await page.getByRole("menubar").getByRole("menuitem", { name: menu, exact: true }).click();
  for (const item of items) await page.getByRole("menuitem", { name: item, exact: true }).click();
  await expect(dialog(page, title)).toBeVisible();
  await expect(page.getByText("Loading…")).toHaveCount(0);
  return dialog(page, title);
}

test("the Layer Manager applies two edited layers as one step: one undo restores both", async ({ page }) => {
  await openWorkbench(page);

  // Two new layers in one go.
  const manager = await openFromMenu(page, ["Format", "Layers"], "Layer Properties Manager");
  await manager.getByRole("button", { name: "New layer" }).click();
  await page.keyboard.press("Enter");
  await manager.getByRole("button", { name: "New layer" }).click();
  await page.keyboard.press("Enter");
  await expect(layerRow(manager, "Layer1")).toBeVisible();
  await expect(layerRow(manager, "Layer2")).toBeVisible();
  await manager.getByRole("button", { name: "OK" }).click();
  await expect(manager).toBeHidden();
  const palette = page.getByRole("grid", { name: "Layers" });
  await expect(layerRow(palette, "Layer2")).toBeVisible();

  // Lock both and freeze one: a single apply.
  const again = await openFromMenu(page, ["Format", "Layers"], "Layer Properties Manager");
  await layerRow(again, "Layer1").getByRole("button", { name: "Lock Layer1" }).click();
  await layerRow(again, "Layer2").getByRole("button", { name: "Lock Layer2" }).click();
  await layerRow(again, "Layer2").getByRole("button", { name: "Freeze Layer2" }).click();
  await again.getByRole("button", { name: "OK" }).click();
  await expect(again).toBeHidden();
  await expect(layerRow(palette, "Layer1").getByRole("button", { name: "Unlock Layer1" })).toBeVisible();
  await expect(layerRow(palette, "Layer2").getByRole("button", { name: "Unlock Layer2" })).toBeVisible();
  await expect(layerRow(palette, "Layer2").getByRole("button", { name: "Thaw Layer2" })).toBeVisible();

  // One undo takes both layers back (and nothing else: the layers are still there).
  await typeCommand(page, "u");
  await expect(layerRow(palette, "Layer1").getByRole("button", { name: "Lock Layer1" })).toBeVisible();
  await expect(layerRow(palette, "Layer2").getByRole("button", { name: "Lock Layer2" })).toBeVisible();
  await expect(layerRow(palette, "Layer2").getByRole("button", { name: "Freeze Layer2" })).toBeVisible();
});

test("the Layer Manager shows the engine's refusal on the row it names", async ({ page }) => {
  await openWorkbench(page);
  const manager = await openFromMenu(page, ["Format", "Layers"], "Layer Properties Manager");
  await manager.getByRole("button", { name: "New layer" }).click();
  await page.keyboard.press("Enter");
  // The name the engine does not accept (it validates; the dialog only checks for a clash).
  await layerRow(manager, "Layer1").getByText("Layer1", { exact: true }).dblclick();
  await manager.getByRole("textbox", { name: "Layer name" }).fill("bad/name");
  await page.keyboard.press("Enter");
  await manager.getByRole("button", { name: "OK" }).click();
  await expect(manager.getByRole("alert")).toContainText("bad/name");
  await expect(manager.getByRole("alert")).toContainText("invalid layer name");
  await expect(layerRow(manager, "bad/name").getByRole("note")).toHaveText("invalid layer name");
  await expect(manager).toBeVisible();
  // Nothing was applied.
  await manager.getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("grid", { name: "Layers" }).locator('[data-layer="bad/name"]')).toHaveCount(0);
});

test("Help > About BidCad shows the product name and version, and nothing else", async ({ page }) => {
  await openWorkbench(page);
  const about = await openFromMenu(page, ["Help", "About BidCad"], "About BidCad");
  await expect(about.getByText("BidCad", { exact: true })).toBeVisible();
  await expect(about.getByText(/^Version \d+\.\d+\.\d+/)).toBeVisible();
  await expect(about.getByRole("img", { name: "BidCad" })).toBeVisible();
  await expect(about.getByRole("link")).toHaveCount(0);
  await about.getByRole("button", { name: "Close" }).click();
  await expect(about).toBeHidden();
});

test("the Command Reference lists the commands, starts one, and F1 opens it", async ({ page }) => {
  await openWorkbench(page);
  const reference = await openFromMenu(page, ["Help", "Command Reference"], "Command Reference");
  const search = reference.getByRole("combobox", { name: "Search commands" });
  await expect(search).toBeFocused();
  await search.fill("circle");
  const options = reference.getByRole("option");
  await expect(options.first()).toBeVisible();
  const circle = reference.locator('[role="option"][data-command="circle"]');
  await expect(circle).toContainText("Draw › Circle");
  await expect(circle).toContainText("circle");
  await search.press("Enter");
  await expect(reference).toBeHidden();
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("CIRCLE");
  await canvas(page).focus();
  await page.keyboard.press("Escape");

  await canvas(page).focus();
  await page.keyboard.press("F1");
  await expect(dialog(page, "Command Reference")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog(page, "Command Reference")).toBeHidden();
});

test("Help > Keyboard Shortcuts opens the shortcuts dialog", async ({ page }) => {
  await openWorkbench(page);
  const shortcuts = await openFromMenu(page, ["Help", "Keyboard Shortcuts"], "Keyboard Shortcuts");
  await expect(shortcuts.getByRole("cell", { name: "F1", exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(shortcuts).toBeHidden();
});

test("the Text Style dialog offers the fonts the engine lists", async ({ page }) => {
  await openWorkbench(page);
  const style = await openFromMenu(page, ["Format", "Text Style..."], "Text Style");
  const font = style.getByRole("combobox", { name: "Font" });
  const list = await font.getAttribute("list");
  const options = page.locator(`datalist[id="${list}"] option`);
  // The built-in stroke font is always listed; registered and system fonts follow what the engine reports.
  await expect(options.first()).toHaveAttribute("label", "Built-in stroke font");
  await style.getByRole("button", { name: "Cancel" }).click();
});
