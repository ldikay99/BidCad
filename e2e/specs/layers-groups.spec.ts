// Showing and hiding many layers at once, with the real engine: groups read from the layer names, the
// search, several rows at once, one undo step per action, saved views, and the phone sheet. The drawing
// is synthetic: one line on each layer.
import { expect, type Page, test } from "@playwright/test";
import { entities, openWorkbench, typeCommand, waitForEngineReady } from "../support/workbench.ts";

const NAMES = ["A-DOOR", "A-WALL", "A-ANNO-DIMS", "E-LITE", "E-POWR", "P-FIXT"];

function houseDxf(): string {
  const pairs: (string | number)[] = [0, "SECTION", 2, "TABLES", 0, "TABLE", 2, "LAYER"];
  for (const name of ["0", ...NAMES]) pairs.push(0, "LAYER", 2, name, 70, 0, 62, 7, 6, "CONTINUOUS");
  pairs.push(0, "ENDTAB", 0, "ENDSEC", 0, "SECTION", 2, "ENTITIES");
  NAMES.forEach((name, i) => {
    pairs.push(0, "LINE", 8, name, 10, 0, 20, i * 10, 30, 0, 11, 100, 21, i * 10, 31, 0);
  });
  pairs.push(0, "ENDSEC", 0, "EOF");
  return `${pairs.join("\n")}\n`;
}

async function openHouse(page: Page): Promise<void> {
  await page.getByTestId("file-input").setInputFiles({
    name: "house.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(houseDxf()),
  });
  await expect.poll(() => entities(page)).toBe(NAMES.length);
}

const layers = (page: Page) => page.getByRole("treegrid", { name: "Layers" });
const group = (page: Page, key: string) => page.locator(`[role="row"][data-group="${key}"]`);
const row = (page: Page, name: string) => page.locator(`[role="row"][data-layer="${name}"]`);
const lampOn = (page: Page, name: string) =>
  row(page, name).getByRole("button", { name: `Turn off ${name}` });
const lampOff = (page: Page, name: string) =>
  row(page, name).getByRole("button", { name: `Turn on ${name}` });

test("hides a group in one step, searches, selects several and keeps a saved view", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await openWorkbench(page);
  await openHouse(page);
  await expect(layers(page)).toBeVisible();
  await expect(group(page, "electrical")).toContainText("Electrical");

  // One click on the group's lamp, one undo brings every layer of it back.
  await group(page, "electrical").getByRole("button", { name: "Turn off all layers in Electrical" }).click();
  await expect(lampOff(page, "E-LITE")).toBeVisible();
  await expect(lampOff(page, "E-POWR")).toBeVisible();
  await typeCommand(page, "u");
  await expect(lampOn(page, "E-LITE")).toBeVisible();
  await expect(lampOn(page, "E-POWR")).toBeVisible();

  // Search, then hide what was found.
  const search = page.getByRole("textbox", { name: "Search layers" });
  await search.fill("plumb");
  await expect(row(page, "P-FIXT")).toBeVisible();
  await expect(row(page, "A-WALL")).toBeHidden();
  await page.getByRole("button", { name: "Hide", exact: true }).click();
  await expect(lampOff(page, "P-FIXT")).toBeVisible();
  await search.fill("");

  // Only the two chosen rows stay on.
  await row(page, "A-DOOR").getByRole("gridcell").nth(1).click();
  await row(page, "A-WALL")
    .getByRole("gridcell")
    .nth(1)
    .click({ modifiers: ["Control"] });
  await page.getByRole("button", { name: "Only these" }).click();
  await expect(lampOff(page, "E-LITE")).toBeVisible();
  await expect(lampOn(page, "A-DOOR")).toBeVisible();

  // Save it in the drawing, show everything, and go back to it.
  await page.getByRole("button", { name: "Views" }).click();
  await page.getByRole("textbox", { name: "Name of the view to save" }).fill("Walls and doors");
  await page.getByRole("button", { name: "Save current" }).click();
  await expect(page.getByRole("button", { name: "Delete view Walls and doors" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Show all" }).click();
  await expect(lampOn(page, "E-LITE")).toBeVisible();
  await page.getByRole("button", { name: "Views" }).click();
  await page.getByRole("button", { name: "Walls and doors", exact: true }).click();
  await expect(lampOff(page, "E-LITE")).toBeVisible();

  // A ready-made view built from the names.
  await page.getByRole("button", { name: "Views" }).click();
  await page.getByRole("button", { name: /^Electrical/ }).click();
  await expect(lampOn(page, "E-LITE")).toBeVisible();
  await expect(lampOff(page, "P-FIXT")).toBeVisible();
  expect(errors).toEqual([]);
});

test("hides the layers of a selection from its shortcut menu", async ({ page }) => {
  await openWorkbench(page);
  await openHouse(page);
  await typeCommand(page, "select all");
  await expect(page.getByRole("region", { name: "Properties" })).toContainText("6 objects selected");
  await page.keyboard.press("Enter");
  // A right-click while SELECT still runs would answer its prompt instead of opening the menu.
  const lastPrompt = page.getByRole("log", { name: "Command prompt" }).locator("p").last();
  await expect(lastPrompt).toHaveText(/^\s*Command:\s*$/);
  await page.locator("canvas#bc-canvas").click({ button: "right", position: { x: 300, y: 200 } });
  await page.getByRole("menuitem", { name: "Layers" }).hover();
  await page.getByRole("menuitem", { name: "Hide its layers" }).click();
  for (const name of NAMES) await expect(lampOff(page, name)).toBeVisible();
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 800 }, hasTouch: true });

  test("opens the layers in a sheet with room for the list and hides a group", async ({ page }) => {
    await page.goto("/");
    await waitForEngineReady(page);
    await openHouse(page);
    await page.getByRole("toolbar").getByRole("button", { name: "Layers", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Layers" });
    await expect(sheet.getByRole("region", { name: "Properties" })).toBeHidden();
    await group(page, "architecture")
      .getByRole("button", { name: "Turn off all layers in Architecture" })
      .tap();
    await expect(lampOff(page, "A-WALL")).toBeVisible();
    // Nothing is cut off at the side.
    const views = await sheet.getByRole("button", { name: "Views" }).boundingBox();
    expect((views?.x ?? 0) + (views?.width ?? 0)).toBeLessThanOrEqual(390);
  });
});
