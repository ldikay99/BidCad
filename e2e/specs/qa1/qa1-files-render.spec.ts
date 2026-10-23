// QA-1 regression specs (file opening and canvas rendering across browsers). Each asserts the EXPECTED
// behaviour of a bug found by exploratory testing (docs/qa/qa-1-exploratory.md) and is tracked until the
// issue is fixed (QA1_RUN_FIXME=1 runs the tracked ones for real; they must fail until then).
import { expect, type Page, test } from "@playwright/test";
import { canvas } from "../../support/canvas.ts";
import { bug } from "../../support/qa1.ts";
import { entities, openWorkbench, typeCommand } from "../../support/workbench.ts";

/** How many pixels of the canvas differ clearly from its background colour. */
async function drawnPixels(page: Page): Promise<number> {
  const png = await canvas(page).screenshot();
  return await page.evaluate(async (base64) => {
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    const scratch = new OffscreenCanvas(bitmap.width, bitmap.height);
    const ctx = scratch.getContext("2d");
    if (ctx === null) return -1;
    ctx.drawImage(bitmap, 0, 0);
    // Only the middle of the canvas: the HTML frame/overlays around it are not drawing.
    const x0 = Math.floor(bitmap.width * 0.2);
    const y0 = Math.floor(bitmap.height * 0.2);
    const w = Math.floor(bitmap.width * 0.6);
    const h = Math.floor(bitmap.height * 0.6);
    const data = ctx.getImageData(x0, y0, w, h).data;
    const luma = (i: number) =>
      0.299 * (data[i] ?? 0) + 0.587 * (data[i + 1] ?? 0) + 0.114 * (data[i + 2] ?? 0);
    const background = luma(0);
    let count = 0;
    for (let i = 0; i < data.length; i += 4) if (Math.abs(luma(i) - background) > 60) count++;
    return count;
  }, png.toString("base64"));
}

test("QA1-001 the canvas draws the drawing in every browser", async ({ page, browserName }) => {
  // WebKit (Playwright build): OffscreenCanvas WebGL is unavailable in workers; the canvas stays blank with
  // no fallback and no message. The test runs (and passes) on Chromium and Firefox as a guard.
  test.fixme(browserName === "webkit" && process.env.QA1_RUN_FIXME !== "1", "QA1-001 blank canvas in WebKit");
  await openWorkbench(page);
  await typeCommand(page, "circle 0,0 5");
  await expect.poll(() => entities(page)).toBe(1);
  // Extents then a third of that: the circle's ring lies well inside the middle of the canvas.
  await typeCommand(page, "zoom e");
  await typeCommand(page, "zoom 0.3x");
  await expect.poll(() => drawnPixels(page)).toBeGreaterThan(100);
});

const DXF_HEADER = ["0", "SECTION", "2", "ENTITIES"];
const DXF_FOOTER = ["0", "ENDSEC", "0", "EOF", ""];

bug("QA1-014 a file that cannot be opened is explained without engine error text", async ({ page }) => {
  await openWorkbench(page);
  await page.getByTestId("file-input").setInputFiles({
    name: "empty.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(""),
  });
  await expect(page.getByText("The drawing could not be opened.")).toBeVisible();
  await expect(page.locator("body")).not.toContainText("invalid parameters for");
});

bug(
  "QA1-015 an invalid entity in a DXF (NaN centre, negative radius) is not loaded into the drawing",
  async ({ page }) => {
    await openWorkbench(page);
    const dxf = [
      ...DXF_HEADER,
      "0",
      "CIRCLE",
      "8",
      "0",
      "10",
      "NaN",
      "20",
      "inf",
      "30",
      "0",
      "40",
      "-5",
      ...DXF_FOOTER,
    ];
    await page.getByTestId("file-input").setInputFiles({
      name: "invalid.dxf",
      mimeType: "application/dxf",
      buffer: Buffer.from(dxf.join("\n")),
    });
    await expect(page.getByRole("tab", { name: /invalid\.dxf/ })).toBeVisible();
    await expect.poll(() => entities(page)).toBe(0);
  },
);
