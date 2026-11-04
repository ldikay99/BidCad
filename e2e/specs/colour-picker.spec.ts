// R-39: a colour swatch is a button that opens the colour picker. A layer's colour is changed from the Layers
// palette on a desktop (a popover anchored to the swatch) and on a phone (a bottom sheet); the palette shows
// the layer table it read back from the engine, so the swatch name is the engine's colour for the layer.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { insideViewport, openAt, rectOf, viewportOf } from "../support/qa2.ts";

const SIZES = [
  { name: "desktop 1440x900", width: 1440, height: 900, phone: false },
  { name: "phone 360x740", width: 360, height: 740, phone: true },
] as const;

const layerRow = (page: Page, name: string): Locator => page.locator(`[role="row"][data-layer="${name}"]`);

/** The Layers grid, opening the drawer that holds it on a narrow screen. */
async function showLayers(page: Page, phone: boolean): Promise<Locator> {
  const grid = page.getByRole("grid", { name: "Layers" });
  if (phone) await page.getByRole("button", { name: "Layers", exact: true }).click();
  await expect(grid).toBeVisible();
  return grid;
}

/** Adds a layer named `name` and returns its row. */
async function addLayer(page: Page, name: string): Promise<Locator> {
  await page.getByRole("button", { name: "New layer" }).click();
  await expect(page.getByRole("textbox", { name: "Layer name" })).toBeFocused();
  await page.keyboard.type(name);
  await page.keyboard.press("Enter");
  const row = layerRow(page, name);
  await expect(row).toBeVisible();
  return row;
}

for (const size of SIZES) {
  test.describe(size.name, () => {
    test("choosing a colour in a layer's swatch changes the layer, once", async ({ page }) => {
      await openAt(page, size);
      await showLayers(page, size.phone);
      const row = await addLayer(page, "Walls");
      const swatch = row.getByRole("button", { name: /^Color of Walls: / });
      await expect(swatch).toHaveAccessibleName("Color of Walls: Index 7, White");

      await swatch.click();
      const picker = page.getByRole("dialog", { name: "Color of Walls" });
      await expect(picker).toBeVisible();
      // The picker fits the screen (a popover next to the swatch, or a sheet at the bottom of a phone).
      await expect.poll(async () => insideViewport(await rectOf(picker), viewportOf(page))).toBe(true);
      // A layer's colour is an index or a true colour: ByLayer and ByBlock are not offered.
      await expect(picker.getByRole("button", { name: "ByLayer" })).toHaveCount(0);
      await expect(picker.getByRole("button", { name: "ByBlock" })).toHaveCount(0);

      await picker.getByRole("gridcell", { name: "Index 1, Red" }).click();
      await expect(picker).toBeHidden();
      // The palette reads the layer back from the engine: its colour is now red.
      await expect(row.getByRole("button", { name: /^Color of Walls: / })).toHaveAccessibleName(
        "Color of Walls: Index 1, Red",
      );
      // The click on the picker did not make the layer current.
      await expect(row).not.toHaveAttribute("data-current", "");
    });

    test("a true colour typed as hex reaches the layer", async ({ page }) => {
      await openAt(page, size);
      await showLayers(page, size.phone);
      const row = await addLayer(page, "Doors");
      await row.getByRole("button", { name: /^Color of Doors: / }).click();
      const picker = page.getByRole("dialog", { name: "Color of Doors" });
      await picker.getByRole("tab", { name: "True Color" }).click();
      const hex = picker.getByRole("textbox", { name: "Hex" });
      await hex.fill("336699");
      await hex.press("Enter");
      // An adjustment applies and keeps the picker open (a sheet on a phone hides the page behind it).
      await expect(picker).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(picker).toBeHidden();
      await expect(row.getByRole("button", { name: /^Color of Doors: / })).toHaveAccessibleName(
        "Color of Doors: Red 51, green 102, blue 153 (#336699)",
      );
    });

    test("Escape closes the picker and leaves the layer as it was", async ({ page }) => {
      await openAt(page, size);
      await showLayers(page, size.phone);
      const row = await addLayer(page, "Windows");
      await row.getByRole("button", { name: /^Color of Windows: / }).click();
      const picker = page.getByRole("dialog", { name: "Color of Windows" });
      await picker.getByRole("tab", { name: "True Color" }).click();
      // A preview typed into the picker is not applied until Enter or blur.
      await picker.getByRole("textbox", { name: "Hex" }).fill("123456");
      await page.keyboard.press("Escape");
      await expect(picker).toBeHidden();
      await expect(row.getByRole("button", { name: /^Color of Windows: / })).toHaveAccessibleName(
        "Color of Windows: Index 7, White",
      );
    });
  });
}

test("a colour change is one undo step", async ({ page }) => {
  await openAt(page, SIZES[0]);
  await showLayers(page, false);
  const row = await addLayer(page, "Walls");
  await row.getByRole("button", { name: /^Color of Walls: / }).click();
  await page
    .getByRole("dialog", { name: "Color of Walls" })
    .getByRole("gridcell", { name: "Index 5, Blue" })
    .click();
  await expect(row.getByRole("button", { name: /^Color of Walls: / })).toHaveAccessibleName(
    "Color of Walls: Index 5, Blue",
  );
  await page
    .getByRole("toolbar", { name: "Quick access toolbar" })
    .getByRole("button", { name: "Undo" })
    .click();
  await expect(row.getByRole("button", { name: /^Color of Walls: / })).toHaveAccessibleName(
    "Color of Walls: Index 7, White",
  );
});
