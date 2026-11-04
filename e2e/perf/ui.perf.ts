// Interface responsiveness in the production build: opening the colour picker from a layer's swatch and
// opening the Layer Properties Manager from the Format menu (first open, which loads its code, and later
// opens). Each is timed inside the page, from the click to the second painted frame after the dialog is
// in the document with its content (no "Loading…" placeholder).

import { expect, type Locator, type Page, test } from "@playwright/test";
import { openWorkbench } from "../support/workbench.ts";
import { installProbe, median } from "./probe.ts";
import { loadAverage, Results } from "./results.ts";

const OPENS = 7;

/** Clicks `target` inside the page and resolves with the milliseconds until the dialog `name` painted. */
async function timedOpen(target: Locator, name: string): Promise<number> {
  return target.evaluate(async (el, dialogName) => {
    const shown = (): boolean =>
      [...document.querySelectorAll('[role="dialog"]')].some(
        (d) =>
          (d.getAttribute("aria-label") === dialogName ||
            document.getElementById(d.getAttribute("aria-labelledby") ?? "")?.textContent?.trim() ===
              dialogName) &&
          !d.textContent?.includes("Loading…"),
      );
    const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve(null)));
    const start = performance.now();
    (el as HTMLElement).click();
    while (!shown()) {
      await new Promise((resolve) => setTimeout(resolve, 0));
      if (performance.now() - start > 10_000) return Number.NaN;
    }
    await frame();
    await frame();
    return performance.now() - start;
  }, name);
}

async function closeDialog(page: Page, name: string): Promise<void> {
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name })).toBeHidden();
}

test("colour picker and Layer Manager open times", async ({ page }) => {
  test.setTimeout(5 * 60_000);
  const load = loadAverage();
  await installProbe(page);
  await openWorkbench(page);
  const results = new Results("ui");

  const row = page.locator('[role="row"][data-layer="0"]').first();
  await expect(row).toBeVisible();
  const swatch = row.getByRole("button", { name: /^Color of 0: / });
  const picker: number[] = [];
  for (let i = 0; i < OPENS; i += 1) {
    picker.push(await timedOpen(swatch, "Color of 0"));
    await closeDialog(page, "Color of 0");
  }
  results.add("ui.colorPicker.open.ms", median(picker.slice(1)), load, `first ${picker[0]?.toFixed(1)} ms`);

  const manager: number[] = [];
  for (let i = 0; i < OPENS; i += 1) {
    await page.getByRole("menubar").getByRole("menuitem", { name: "Format", exact: true }).click();
    const item = page.getByRole("menuitem", { name: "Layers", exact: true });
    await expect(item).toBeVisible();
    manager.push(await timedOpen(item, "Layer Properties Manager"));
    await closeDialog(page, "Layer Properties Manager");
  }
  // Whether the dialog's code came with the click or before it (production builds load it in idle time).
  const chunk = await page.evaluate(() => {
    const r = performance
      .getEntriesByType("resource")
      .find((e) => /\/LayerManagerDialog-[\w-]+\.js$/.test(e.name)) as PerformanceResourceTiming | undefined;
    return r
      ? `its chunk was fetched in ${(r.responseEnd - r.startTime).toFixed(0)} ms`
      : "its chunk was not fetched";
  });
  results.add("ui.layerManager.first.ms", manager[0] ?? Number.NaN, load, `first opening; ${chunk}`);
  results.add("ui.layerManager.open.ms", median(manager.slice(1)), load, `median of ${manager.length - 1}`);
});
