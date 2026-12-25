// Picture formats with the real engine: the frame in the 3D view follows the shape and lets the view be
// turned through it, a small picture is rendered and saved as a JPEG without rendering it again, and the
// choices are still there after a reload.
import { expect, type Page, test } from "@playwright/test";
import { canvas } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { openWorkbench, typeCommand, waitForEngineReady } from "../support/workbench.ts";

/** A one-room house in millimetres, made into a 3D model. */
async function openHouse(page: Page): Promise<void> {
  await openWorkbench(page);
  await typeCommand(page, "insunits 4");
  await typeCommand(page, "-layer M A-WALL ");
  await typeCommand(page, "rectang 0,0 6000,4500");
  await typeCommand(page, "rectang 200,200 5800,4300");
  await typeCommand(page, "zoom e");
  await page.getByRole("button", { name: "3D from Plan" }).click();
  const panel = page.getByRole("dialog", { name: "3D from Plan" });
  const create = panel.getByRole("button", { name: "Create 3D model" });
  await expect(create).toBeEnabled({ timeout: 30_000 });
  await create.click();
  await expect(panel).toBeHidden({ timeout: 30_000 });
  await expect(page.getByTestId("view-cube")).toBeVisible({ timeout: 30_000 });
}

async function box(page: Page, testId: string) {
  const found = await page.getByTestId(testId).boundingBox();
  if (found === null) throw new Error(`${testId} is not visible`);
  return found;
}

test("shapes, the frame in the view and the file types", async ({ page }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));

  await openHouse(page);
  await page.getByRole("button", { name: "Render a picture" }).click();
  const render = page.getByRole("dialog", { name: "Render" });
  await expect(render.getByRole("button", { name: "Render picture" })).toBeVisible({ timeout: 30_000 });

  // The frame is the largest box of the shape of the picture in the canvas.
  const surface = await canvas(page).boundingBox();
  if (surface === null) throw new Error("the canvas is not visible");
  const frameIs = async (ratio: number) => {
    await expect
      .poll(async () => {
        const frame = await box(page, "render-frame");
        return (
          (Math.abs(frame.width - surface.width) < 1 || Math.abs(frame.height - surface.height) < 1) &&
          Math.abs(frame.width / frame.height - ratio) < 0.02
        );
      })
      .toBe(true);
  };
  await frameIs(16 / 9);
  await render.getByRole("radio", { name: "Wide, 21:9" }).click();
  await frameIs(21 / 9);
  await render.getByRole("radio", { name: "Vertical, 9:16" }).click();
  await frameIs(9 / 16);
  await render.getByRole("radio", { name: "Wide, 21:9" }).click();

  // Dragging in the dimmed part and in the picture both turn the view.
  const cube = page.getByTestId("view-cube");
  // Right of the palette and of the hints; above, below the switches for walking and for the views.
  const x = surface.x + surface.width * 0.66;
  for (const y of [surface.y + 60, surface.y + surface.height / 2]) {
    const before = await cube.getAttribute("data-camera");
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x - 60, y + 4, { steps: 5 });
    await page.mouse.up();
    await expect.poll(() => cube.getAttribute("data-camera"), { timeout: 30_000 }).not.toBe(before);
  }

  // A tiny picture of an own size, then saved as JPEG.
  await render.getByRole("radio", { name: "Custom, your size" }).click();
  await render.getByLabel("Width (pixels)").fill("96");
  await render.getByLabel("Height (pixels)").fill("128");
  await render.getByRole("textbox", { name: "Name for this size" }).fill("Thumbnail");
  await render.getByRole("button", { name: "Save size" }).click();
  await render.getByRole("button", { name: "Render picture" }).click();
  const pictures = render.getByRole("list", { name: "Pictures" });
  await expect(pictures).toContainText("96 × 128 pixels", { timeout: 120_000 });
  await pictures.getByRole("combobox", { name: "File type" }).click();
  await page.getByRole("option", { name: "JPEG" }).click();
  const download = page.waitForEvent("download");
  await pictures.getByRole("button", { name: "Download JPEG" }).click();
  // One browser writes the space as "_".
  expect((await download).suggestedFilename()).toMatch(/^Current[ _]view\.jpg$/);
  await expect(pictures.getByRole("listitem")).toHaveCount(1);

  // Remembered on this computer.
  await page.reload();
  await waitForEngineReady(page);
  await openHouse(page);
  await page.getByRole("button", { name: "Render a picture" }).click();
  await expect(render.getByRole("radio", { name: "Custom, your size" })).toBeChecked({ timeout: 30_000 });
  await expect(render.getByRole("list", { name: "My sizes" })).toContainText("Thumbnail");

  // One browser reports what the reload above cancelled as errors of the service worker.
  const cancelled = /A ServiceWorker intercepted the request and encountered an unexpected error/;
  expect(errors.filter((e) => !cancelled.test(e))).toEqual([]);
});
