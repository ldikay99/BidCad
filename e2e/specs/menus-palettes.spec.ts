// The menu bar, the Layers palette and the Properties palette against the real engine in the production
// bundle: File > New adds a tab, Draw > Circle starts the command (the prompt changes), a layer is created,
// made current and turned off from the palette, the selected circle's layer shows in Properties and can
// be changed there, and the canvas follows the light and dark themes.
import { expect, type Locator, type Page, test } from "@playwright/test";
import {
  canvasHost,
  commandLine,
  entities,
  history,
  openWorkbench,
  typeCommand,
} from "../support/workbench.ts";

const prompt = (page: Page) => page.getByRole("log", { name: "Command prompt" });
const layersGrid = (page: Page) => page.getByRole("grid", { name: "Layers" });
const layerRow = (page: Page, name: string): Locator => page.locator(`[role="row"][data-layer="${name}"]`);
const properties = (page: Page) => page.getByRole("region", { name: "Properties" });

test("File > New Drawing creates a tab", async ({ page }) => {
  await openWorkbench(page);
  const tabs = page.getByRole("tab", { name: /Drawing/ });
  await expect(tabs).toHaveCount(1);
  await page.getByRole("menuitem", { name: "File" }).click();
  await page.getByRole("menuitem", { name: /New Drawing \(Metric\)/ }).click();
  await expect(tabs).toHaveCount(2);
  await expect(page.getByRole("menu")).toHaveCount(0);
});

test("Draw > Circle > Center, Radius starts the command", async ({ page }) => {
  await openWorkbench(page);
  await expect(prompt(page)).toContainText("Command:");
  await page.getByRole("menuitem", { name: "Draw" }).click();
  await page.getByRole("menuitem", { name: "Circle", exact: true }).click();
  await page.getByRole("menuitem", { name: /Center, Radius/ }).click();
  await expect(prompt(page)).toContainText("CIRCLE");
  await expect(prompt(page)).toContainText("Specify center point");
  await expect(history(page)).toContainText("Command: CIRCLE");
  await page.locator("canvas#bc-canvas").focus();
  await page.keyboard.press("Escape");
  await expect(prompt(page)).toContainText("Command:");
});

test("a tool of the Draw set starts its command and shows the tooltip with the command id", async ({
  page,
}) => {
  await openWorkbench(page);
  const line = page
    .getByRole("complementary", { name: "Tool sets" })
    .getByRole("button", { name: "Line", exact: true });
  await line.hover();
  await expect(page.getByRole("tooltip")).toContainText("LINE");
  await line.click();
  await expect(prompt(page)).toContainText("LINE");
});

test("the quick access toolbar undoes the last drawing", async ({ page }) => {
  await openWorkbench(page);
  await commandLine(page).click();
  await page.keyboard.type("circle 0,0 5 ");
  await expect.poll(() => entities(page)).toBe(1);
  await page
    .getByRole("toolbar", { name: "Quick access toolbar" })
    .getByRole("button", { name: "Undo" })
    .click();
  await expect.poll(() => entities(page)).toBe(0);
});

test("Layers palette: create a layer, make it current, turn it off", async ({ page }) => {
  await openWorkbench(page);
  await expect(layersGrid(page)).toBeVisible();
  await expect(layerRow(page, "0")).toHaveAttribute("data-current", "");

  await page.getByRole("button", { name: "New layer" }).click();
  const name = page.getByRole("textbox", { name: "Layer name" });
  await expect(name).toBeFocused();
  await page.keyboard.type("Walls");
  await page.keyboard.press("Enter");
  await expect(layerRow(page, "Walls")).toBeVisible();

  await layerRow(page, "Walls").getByText("Walls", { exact: true }).dblclick();
  await expect(layerRow(page, "Walls")).toHaveAttribute("data-current", "");
  await expect(layerRow(page, "0")).not.toHaveAttribute("data-current", "");

  await layerRow(page, "Walls").getByRole("button", { name: "Turn off Walls" }).click();
  await expect(layerRow(page, "Walls").getByRole("button", { name: "Turn on Walls" })).toBeVisible();
});

test("Properties palette shows the selected circle's layer and changes it", async ({ page }) => {
  await openWorkbench(page);
  await expect(properties(page)).toContainText("0 objects selected");
  await commandLine(page).click();
  await page.keyboard.type("circle 0,0 5 ");
  await expect.poll(() => entities(page)).toBe(1);
  await page.keyboard.type("select l  ");
  await expect(properties(page)).toContainText("1 object selected");
  await expect(properties(page).getByRole("combobox", { name: "Layer" })).toHaveText("0");
  await expect(properties(page).getByLabel("Radius")).toHaveValue("5");

  await page.getByRole("button", { name: "New layer" }).click();
  await expect(page.getByRole("textbox", { name: "Layer name" })).toBeFocused();
  await page.keyboard.type("Walls");
  await page.keyboard.press("Enter");
  await properties(page).getByRole("combobox", { name: "Layer" }).click();
  await expect(page.getByRole("option", { name: "Walls" })).toHaveCount(1);
  await page.getByRole("option", { name: "Walls" }).click();
  await expect(properties(page).getByRole("combobox", { name: "Layer" })).toHaveText("Walls");
  // The change reached the drawing: the palette reads it back from the engine.
  await page.keyboard.press("Escape");
});

test("the canvas background follows the light and dark themes", async ({ page }) => {
  await openWorkbench(page);
  const canvas = page.locator("canvas#bc-canvas");
  await expect(page.locator(".bidcad-root").first()).toHaveAttribute("data-theme", "dark");
  const luminance = async () => {
    const png = await canvas.screenshot();
    return await page.evaluate(async (base64) => {
      const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
      const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
      const scratch = new OffscreenCanvas(bitmap.width, bitmap.height);
      const context = scratch.getContext("2d");
      if (context === null) return -1;
      context.drawImage(bitmap, 0, 0);
      const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height);
      let total = 0;
      for (let i = 0; i < data.length; i += 4) {
        total += 0.2126 * (data[i] ?? 0) + 0.7152 * (data[i + 1] ?? 0) + 0.0722 * (data[i + 2] ?? 0);
      }
      return total / (data.length / 4) / 255;
    }, png.toString("base64"));
  };
  await expect.poll(luminance, { message: "dark canvas" }).toBeLessThan(0.3);
  await page.getByRole("button", { name: "Switch to light theme" }).click();
  await expect(page.locator(".bidcad-root").first()).toHaveAttribute("data-theme", "light");
  await expect.poll(luminance, { message: "light canvas" }).toBeGreaterThan(0.7);
  await page.getByRole("button", { name: "Switch to dark theme" }).click();
  await expect.poll(luminance, { message: "dark canvas again" }).toBeLessThan(0.3);
  await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready");
});

test("is dark whatever the system prefers", async ({ browser }) => {
  const context = await browser.newContext({
    colorScheme: "light",
    baseURL: test.info().project.use.baseURL ?? "",
  });
  const page = await context.newPage();
  try {
    await openWorkbench(page);
    await expect(page.locator(".bidcad-root").first()).toHaveAttribute("data-theme", "dark");
  } finally {
    await context.close();
  }
});

test("typing a command still works with the focus in the layers grid", async ({ page }) => {
  await openWorkbench(page);
  // Click the name: the middle of the row may be a control (the colour swatch opens its picker).
  await layerRow(page, "0").getByRole("gridcell").nth(1).click();
  await page.keyboard.type("circle 0,0 3 ");
  await expect.poll(() => entities(page)).toBe(1);
  await typeCommand(page, "u");
  await expect.poll(() => entities(page)).toBe(0);
});
