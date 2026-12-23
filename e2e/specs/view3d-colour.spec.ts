// The colour of a finished picture with the real engine: a small picture is rendered once, a look and a slider
// change it at once, undo takes it back, and it is still the same picture. Then it is saved in 16 bits without
// the sky, rendered once more, and both are saved together.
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

/** The shares of a PNG's pixels that are clear, and that are not clear at all. */
const clear = (page: Page, png: Buffer) =>
  page.evaluate(async (text) => {
    const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    const context = new OffscreenCanvas(image.width, image.height).getContext("2d");
    context?.drawImage(image, 0, 0);
    const data = context?.getImageData(0, 0, image.width, image.height).data ?? [];
    let [empty, full] = [0, 0];
    for (let i = 3; i < data.length; i += 4) {
      if (data[i] === 0) empty++;
      if (data[i] === 255) full++;
    }
    return { empty: (4 * empty) / data.length, full: (4 * full) / data.length };
  }, png.toString("base64"));

test("a finished picture changes its colours without being rendered again", async ({ page }) => {
  test.setTimeout(720_000);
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
  const cube = page.getByTestId("view-cube");
  await expect(cube).toBeVisible();
  // Seen from the front, so that there is sky over it.
  await cube.locator('[data-direction="0,-1,0"]').click();
  await expect
    .poll(async () => Math.abs(Number((await cube.getAttribute("data-camera"))?.split(",")[1] ?? 90)))
    .toBeLessThan(3);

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
  const pictures = render.getByRole("list", { name: "Pictures", exact: true });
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
  const seen = await clear(page, file);
  expect(seen.empty).toBeGreaterThan(0.02);
  expect(seen.full).toBeGreaterThan(0.1);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/export-card.png` });
  const last = render.getByRole("button", { name: "Last pictures (1)" });
  await last.click();
  await last.scrollIntoViewIfNeeded();
  await expect(render.getByRole("list", { name: "Last pictures" }).getByRole("listitem")).toHaveCount(1);
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/export-last.png` });

  // Rendered once more from the same place, and both saved in one go.
  await pictures.getByRole("button", { name: "Again" }).click();
  await expect(pictures.getByRole("listitem")).toHaveCount(2);
  await expect(render.getByRole("button", { name: "Last pictures (2)" })).toBeVisible({ timeout: 240_000 });
  const packed = page.waitForEvent("download");
  await render.getByRole("button", { name: "Download all 2" }).click();
  const zip = await readFile(await (await packed).path());
  expect(zip.subarray(0, 2).toString()).toBe("PK");
  for (const name of ["Current view.png", "Current view (2).png"]) expect(zip.includes(name)).toBe(true);
  await expect(render.getByText("Saved 2 pictures.")).toBeVisible();
  expect(errors).toEqual([]);
});
