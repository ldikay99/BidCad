// QA-1 regression specs (layout, palettes, dialogs, i18n). Each asserts the EXPECTED behaviour of a bug found
// by exploratory testing (docs/qa/qa-1-exploratory.md) and is tracked with `bug(...)` = test.fixme until
// the issue is fixed (QA1_RUN_FIXME=1 runs them for real; they must fail until then).
import { expect, type Locator, type Page, test } from "@playwright/test";
import { screenPoint } from "../../support/canvas.ts";
import { bug, clickMenu, dialogReady, propertiesPalette } from "../../support/qa1.ts";
import { history, openWorkbench, typeCommand } from "../../support/workbench.ts";

const layerRow = (page: Page, name: string): Locator => page.locator(`[role="row"][data-layer="${name}"]`);

test("QA1-002 Zoom Extents keeps the whole drawing above the docked command line", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "rectang 0,0 40,30");
  const overlays = page.getByTestId("canvas-overlays");
  const before = await overlays.getAttribute("data-view");
  await typeCommand(page, "zoom e");
  await expect(overlays).not.toHaveAttribute("data-view", before ?? "");
  // The bottom edge of the rectangle (y = 0) must be visible above the command line panel.
  const bottomEdge = await screenPoint(page, 20, 0);
  const panel = await history(page).boundingBox();
  if (panel === null) throw new Error("the command history is not visible");
  expect(bottomEdge.y).toBeLessThan(panel.y);
});

bug(
  "QA1-010 the Layers palette shows linetype and lineweight names without truncating them",
  async ({ page }) => {
    await openWorkbench(page);
    const row = layerRow(page, "0");
    await expect(row).toContainText("Continuous");
    const clipped = await row
      .locator('[role="gridcell"]')
      .evaluateAll((cells) =>
        cells
          .filter((c) => c.scrollWidth > c.clientWidth && (c.textContent ?? "").trim() !== "")
          .map((c) => c.textContent),
      );
    expect(clipped).toEqual([]);
  },
);

// Fixed by Q.13b: the swatch is a button that opens the colour picker (see e2e/specs/colour-picker.spec.ts).
test("QA1-010 clicking a layer's colour swatch in the Layers palette opens the colour picker", async ({
  page,
}) => {
  await openWorkbench(page);
  await layerRow(page, "0")
    .getByRole("button", { name: /^Color of 0: / })
    .click();
  await expect(page.getByRole("dialog", { name: "Color of 0" })).toBeVisible();
});

bug("QA1-012 the Units dialog updates the Units shown in the Properties palette", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Format", "Units..."]);
  const dialog = await dialogReady(page, "Drawing Units");
  await dialog.getByRole("combobox").last().click();
  await page.getByRole("option", { name: "Meters", exact: true }).click();
  await dialog.getByRole("button", { name: "OK" }).click();
  await expect(dialog).toBeHidden();
  await expect(propertiesPalette(page)).toContainText("Meters");
});

bug("QA1-016 Esc closes the Layer Properties Manager on the first press", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Format", "Layers"]);
  const dialog = await dialogReady(page, "Layer Properties Manager");
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden({ timeout: 2_000 });
});

bug("QA1-018 the Hatch dialog names every pattern swatch in full", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Draw", "Hatch..."]);
  const dialog = await dialogReady(page, "Hatch and Gradient");
  const truncated = await dialog.getByRole("radio").evaluateAll((swatches) =>
    swatches
      .filter((s) => {
        const name = s.getAttribute("aria-label") ?? "";
        const shown = (s.textContent ?? "").trim();
        return shown !== "" && shown !== name;
      })
      .map((s) => s.getAttribute("aria-label")),
  );
  expect(truncated).toEqual([]);
});

test("QA1-007 dimension text of a new drawing uses at most two decimals", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "dimlinear 0,0 10.5,0 5,-2");
  await expect(history(page)).toContainText("Dimension text =");
  await expect(history(page)).not.toContainText(/Dimension text = \d+\.\d{3,}/);
});

test("QA1-026 the dimension unit format list names no platform", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Format", "Dimension Style..."]);
  const manager = await dialogReady(page, "Dimension Style Manager");
  await manager.getByRole("button", { name: "Modify…" }).click();
  const editor = await dialogReady(page, "Modify Dimension Style");
  await editor.getByRole("tab", { name: "Primary Units" }).click();
  await editor.getByRole("combobox", { name: "Unit format" }).first().click();
  await expect(page.getByRole("option", { name: "Decimal (alternate)", exact: true })).toBeVisible();
  await expect(page.getByRole("option", { name: "Windows desktop" })).toHaveCount(0);
});

test.describe("Spanish UI", () => {
  test.use({ locale: "es-ES" });

  test("QA1-026 the dimension unit format list is translated and neutral in Spanish", async ({ page }) => {
    await openWorkbench(page);
    await clickMenu(page, ["Formato", "Estilo de cota..."]);
    const manager = await dialogReady(page, "Administrador de estilos de cota");
    await manager.getByRole("button", { name: "Modificar…" }).click();
    const editor = await dialogReady(page, "Modificar estilo de cota");
    await editor.getByRole("tab", { name: "Unidades principales" }).click();
    await editor.getByRole("combobox", { name: "Formato de unidades" }).first().click();
    await expect(page.getByRole("option", { name: "Decimal (alternativo)", exact: true })).toBeVisible();
    await expect(page.getByRole("option", { name: "Escritorio de Windows" })).toHaveCount(0);
  });

  test("QA1-011 every tool-set tab is translated in Spanish", async ({ page }) => {
    await openWorkbench(page);
    const tabs = page.getByRole("complementary", { name: "Conjuntos de herramientas" }).getByRole("tab");
    await expect(tabs).toHaveCount(8);
    const untranslated = (await tabs.allInnerTexts()).filter((name) =>
      ["Annotate", "Blocks", "Utilities"].includes(name),
    );
    expect(untranslated).toEqual([]);
  });

  test("QA1-011 the Keyboard Shortcuts dialog lists translated command names in Spanish", async ({
    page,
  }) => {
    await openWorkbench(page);
    await clickMenu(page, ["Herramientas", "Atajos de teclado..."]);
    const dialog = await dialogReady(page, "Atajos de teclado");
    // Wait for the list itself (a row with a shortcut), so the negative check below cannot pass early.
    await expect(dialog).toContainText("Ctrl+Z");
    await expect(dialog).not.toContainText(
      /(Select All|Copy with Base Point|Paste as Block|Isometric Plane|Group Selection)/,
    );
  });

  test("QA1-019 Spanish dialogs named by the report do not clip their labels", async ({ page }) => {
    await openWorkbench(page);
    const dialogs = [
      { menu: ["Herramientas", "Configuración de dibujo..."], title: "Configuración de dibujo" },
      { menu: ["Formato", "Unidades..."], title: "Unidades de dibujo" },
      { menu: ["Dibujo", "Sombreado..."], title: "Sombreado y degradado" },
    ];
    for (const { menu, title } of dialogs) {
      await clickMenu(page, menu);
      const dialog = await dialogReady(page, title);
      const clipped = await dialog.evaluate((root) =>
        [...root.querySelectorAll("label, span, div")]
          .filter(
            (e) =>
              e.children.length === 0 &&
              e.scrollWidth > e.clientWidth + 1 &&
              (e.textContent ?? "").trim() !== "",
          )
          .map((e) => e.textContent),
      );
      expect(clipped, title).toEqual([]);
      await page.keyboard.press("Escape");
      await expect(dialog).toBeHidden();
    }
  });

  test("QA1-007 a new drawing opened in a Spanish browser starts in metric units", async ({ page }) => {
    await openWorkbench(page);
    await expect(propertiesPalette(page)).toContainText("Unidades");
    await expect(propertiesPalette(page)).not.toContainText("Pulgadas");
  });
});
