// The colour of a finished picture with the real engine: a small picture is rendered once, a look and a slider
// change it at once, undo takes it back, and it is still the same picture.
// BIDCAD_COLOUR_SHOTS=<folder> keeps the pictures to look at.
import { readFile } from "node:fs/promises";
import { expect as base, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 60_000 });
const SHOTS = process.env.BIDCAD_COLOUR_SHOTS;

/** How bright and how warm the middle of the picture is that the palette shows. */
const tone = (page: Page) =>
  page
    .getByTestId("picture-stage")
    .getByRole("img")
    .first()
    .evaluate((canvas: HTMLCanvasElement) => {
      const small = document.createElement("canvas");
      small.width = small.height = 8;
      const context = small.getContext("2d");
      context?.drawImage(canvas, 0, 0, 8, 8);
      const data = context?.getImageData(0, 0, 8, 8).data ?? [];
      let [r, g, b] = [0, 0, 0];
      for (let i = 0; i < data.length; i += 4) {
        r += data[i] ?? 0;
        g += data[i + 1] ?? 0;
        b += data[i + 2] ?? 0;
      }
      return { light: (r + g + b) / 192, warm: (r - b) / 64 };
    });

test("a finished picture changes its colours without being rendered again", async ({ page }) => {
  test.setTimeout(480_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  await page.setViewportSize({ width: 1366, height: 768 });
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "box 0,0 4,3 2");
  await page
    .getByRole("group", { name: "View mode" })
    .first()
    .getByRole("button", { name: "3D view" })
    .click();
  await expect(page.getByTestId("view-cube")).toBeVisible();

  await page.getByRole("button", { name: "Render a picture" }).click();
  const render = page.getByRole("dialog", { name: "Render" });
  await render.getByRole("button", { name: "Render picture" }).click();
  await render.getByRole("button", { name: "Colour" }).click({ timeout: 240_000 });
  const colour = page.getByRole("dialog", { name: "Colour" });
  const stage = page.getByTestId("picture-stage");
  await expect(stage).toBeVisible();
  await expect.poll(async () => (await tone(page)).light).toBeGreaterThan(5);
  const before = await tone(page);

  // At least 60 % of the view stay free on a laptop.
  const [view, panel] = [await stage.boundingBox(), await colour.boundingBox()];
  const whole = await page.getByTestId("view3d-overlay").boundingBox();
  if (view === null || panel === null || whole === null) throw new Error("the palette must show");
  expect((whole.width - panel.width) / whole.width).toBeGreaterThan(0.6);

  // A look of its own preview, then a slider with the keyboard.
  await colour.getByRole("button", { name: "Warm evening" }).click();
  await expect.poll(async () => (await tone(page)).warm).toBeGreaterThan(before.warm + 3);
  const exposure = colour.getByRole("slider", { name: "Exposure" });
  const warm = await tone(page);
  await exposure.focus();
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  await expect.poll(async () => (await tone(page)).light).toBeLessThan(warm.light - 5);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/colour-1366.png` });
  await colour.getByRole("button", { name: "Compare before and after" }).click();
  await expect(page.getByRole("slider", { name: "Line between before and after" })).toBeVisible();
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/colour-compare.png` });
  await colour.getByRole("button", { name: "Compare before and after" }).click();

  // The drawing has it: undo reaches the picture too.
  const dark = (await tone(page)).light;
  await typeCommand(page, "u");
  await expect.poll(async () => (await tone(page)).light).toBeGreaterThan(dark + 1);

  // The file is what is seen, and nothing was rendered again.
  await colour.getByRole("button", { name: "Close" }).click();
  await page.getByRole("button", { name: "Render a picture" }).click();
  const pictures = render.getByRole("list", { name: "Pictures" });
  await expect(pictures.getByRole("listitem")).toHaveCount(1);
  await pictures.getByRole("combobox", { name: "File type" }).click();
  await page.getByRole("option", { name: "PNG, 16 bits for editing" }).click();
  await pictures.getByRole("checkbox", { name: "Transparent where the sky is" }).click();
  const download = page.waitForEvent("download");
  await pictures.getByRole("button", { name: "Download PNG 16" }).click();
  const file = await readFile(await (await download).path());
  // A PNG with 16 bits and with what is transparent.
  expect(file.subarray(1, 4).toString()).toBe("PNG");
  expect([file[24], file[25]]).toEqual([16, 6]);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/export-card.png` });
  const last = render.getByRole("button", { name: "Last pictures (1)" });
  await last.click();
  await last.scrollIntoViewIfNeeded();
  await expect(render.getByRole("list", { name: "Last pictures" }).getByRole("listitem")).toHaveCount(1);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/export-last.png` });
  expect(errors).toEqual([]);
});
