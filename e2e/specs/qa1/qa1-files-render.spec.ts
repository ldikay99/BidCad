// QA-1 regression specs (file opening and canvas rendering across browsers). Each asserts the EXPECTED
// behaviour of a bug found by exploratory testing (docs/qa/qa-1-exploratory.md) and is tracked until the
// issue is fixed (QA1_RUN_FIXME=1 runs the tracked ones for real; they must fail until then).
import { expect, type Page, test } from "@playwright/test";
import { canvas, screenPoint } from "../../support/canvas.ts";
import { entities, history, openWorkbench, typeCommand } from "../../support/workbench.ts";

/** The engine's view as the overlays carry it: centre, drawing units per pixel, canvas size. */
async function view(page: Page): Promise<{ cx: number; cy: number; pixelSize: number }> {
  const raw = (await page.getByTestId("canvas-overlays").getAttribute("data-view")) ?? "";
  const [cx, cy, pixelSize] = raw.split(",").map(Number);
  return { cx: cx ?? Number.NaN, cy: cy ?? Number.NaN, pixelSize: pixelSize ?? Number.NaN };
}

/** Zooms to a window of the drawing and waits until the overlays know the new view. */
async function zoomWindow(page: Page, a: string, b: string): Promise<void> {
  const overlays = page.getByTestId("canvas-overlays");
  const before = await overlays.getAttribute("data-view");
  await typeCommand(page, `zoom w ${a} ${b}`);
  await expect(overlays).not.toHaveAttribute("data-view", before ?? "");
}

/** The brightness (0–255) of the canvas at drawing points, from one screenshot of the canvas. */
async function lumaAt(page: Page, points: ReadonlyArray<readonly [number, number]>): Promise<number[]> {
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  const at: Array<[number, number]> = [];
  for (const [x, y] of points) {
    const p = await screenPoint(page, x, y);
    at.push([Math.round(p.x - box.x), Math.round(p.y - box.y)]);
  }
  // CSS scale: the points are CSS pixels (WebKit runs at a device pixel ratio of 2).
  const png = await canvas(page).screenshot({ scale: "css" });
  return await page.evaluate(
    async ({ base64, at }) => {
      const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
      const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
      const scratch = new OffscreenCanvas(bitmap.width, bitmap.height);
      const ctx = scratch.getContext("2d");
      if (ctx === null) return at.map(() => -1);
      ctx.drawImage(bitmap, 0, 0);
      return at.map(([x, y]) => {
        const d = ctx.getImageData(x, y, 1, 1).data;
        return 0.299 * (d[0] ?? 0) + 0.587 * (d[1] ?? 0) + 0.114 * (d[2] ?? 0);
      });
    },
    { base64: png.toString("base64"), at },
  );
}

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
  // WebKit (Playwright build on Linux) offers neither WebGPU nor WebGL in workers: the renderer falls back
  // to the canvas's 2D context there instead of leaving it blank.
  await openWorkbench(page);
  const host = page.getByTestId("canvas-host");
  await expect(host).toHaveAttribute("data-gpu", "ready");
  if (browserName === "webkit")
    await expect(host).toHaveAttribute("data-gpu-backend", /^(webgpu|webgl2|canvas2d)$/);
  await expect(page.getByTestId("engine-status")).toHaveCount(0);
  await typeCommand(page, "circle 0,0 5");
  await expect.poll(() => entities(page)).toBe(1);
  // Extents then a third of that: the circle's ring lies well inside the middle of the canvas.
  await typeCommand(page, "zoom e");
  await typeCommand(page, "zoom 0.3x");
  await expect.poll(() => drawnPixels(page)).toBeGreaterThan(100);
});

/** The brightest pixel (luma 0–255) within `r` CSS pixels of each page position, from one canvas screenshot. */
async function brightestNear(
  page: Page,
  points: ReadonlyArray<{ x: number; y: number }>,
  r = 2,
): Promise<number[]> {
  const box = await canvas(page).boundingBox();
  if (box === null) throw new Error("the canvas is not visible");
  const png = await canvas(page).screenshot({ scale: "css" });
  return await page.evaluate(
    async ({ base64, at, r }) => {
      const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
      const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
      const scratch = new OffscreenCanvas(bitmap.width, bitmap.height);
      const ctx = scratch.getContext("2d");
      if (ctx === null) return at.map(() => -1);
      ctx.drawImage(bitmap, 0, 0);
      return at.map(([x, y]) => {
        const d = ctx.getImageData(Math.round(x ?? 0) - r, Math.round(y ?? 0) - r, 2 * r + 1, 2 * r + 1).data;
        let best = 0;
        for (let i = 0; i < d.length; i += 4) {
          best = Math.max(best, 0.299 * (d[i] ?? 0) + 0.587 * (d[i + 1] ?? 0) + 0.114 * (d[i + 2] ?? 0));
        }
        return best;
      });
    },
    { base64: png.toString("base64"), at: points.map((p) => [p.x - box.x, p.y - box.y]), r },
  );
}

for (const dpr of [1, 1.25, 2]) {
  test.describe(`at a device pixel ratio of ${dpr}`, () => {
    test.use({ deviceScaleFactor: dpr });

    test("QA1-022 a middle-button drag keeps the grabbed drawing point under the pointer", async ({
      page,
    }) => {
      await openWorkbench(page);
      await typeCommand(page, "circle 0,0 5");
      await expect.poll(() => entities(page)).toBe(1);
      const overlays = page.getByTestId("canvas-overlays");
      // Each zoom must reach the overlays before the next step reads the view.
      for (const zoom of ["zoom e", "zoom 0.5x"]) {
        const was = await overlays.getAttribute("data-view");
        await typeCommand(page, zoom);
        await expect(overlays).not.toHaveAttribute("data-view", was ?? "");
      }
      const before = await overlays.getAttribute("data-view");
      // Grab the circle's rightmost point and drag it in a few quick steps (moves the main thread
      // coalesces), then release: the point must end exactly under the pointer.
      const grab = await screenPoint(page, 5, 0);
      const to = { x: grab.x + 137.5, y: grab.y + 61.25 };
      await page.mouse.move(grab.x, grab.y, { steps: 2 });
      await page.mouse.down({ button: "middle" });
      await page.mouse.move(to.x, to.y, { steps: 5 });
      await page.mouse.up({ button: "middle" });
      await expect(overlays).not.toHaveAttribute("data-view", before ?? "");
      await expect
        .poll(async () => {
          const p = await screenPoint(page, 5, 0);
          return Math.hypot(p.x - to.x, p.y - to.y);
        })
        .toBeLessThan(1);
      // The pixels agree: the ring is drawn under the release point (the pointer moves away first so the
      // crosshair is not what is seen there).
      const box = await canvas(page).boundingBox();
      if (box === null) throw new Error("the canvas is not visible");
      await page.mouse.move(box.x + 8, box.y + box.height - 8, { steps: 2 });
      await expect.poll(async () => (await brightestNear(page, [to]))[0] ?? 0).toBeGreaterThan(100);
    });
  });
}

const DXF_HEADER = ["0", "SECTION", "2", "ENTITIES"];
const DXF_FOOTER = ["0", "ENDSEC", "0", "EOF", ""];

test("QA1-014 a file that cannot be opened is explained without engine error text", async ({ page }) => {
  await openWorkbench(page);
  await page.getByTestId("file-input").setInputFiles({
    name: "garbage.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from("this is not a drawing\nat all\n"),
  });
  const notice = page.getByRole("alert");
  await expect(notice).toContainText("This file could not be opened because");
  await expect(notice).toContainText("garbage.dxf");
  await expect(page.locator("body")).not.toContainText("invalid parameters for");
  // The parser's own words are one click away, not on the page.
  await notice.getByRole("button", { name: "Details" }).click();
  await expect(notice.locator("p.font-mono")).not.toBeEmpty();
});

test("QA1-014 an empty file says it is empty", async ({ page }) => {
  await openWorkbench(page);
  await page.getByTestId("file-input").setInputFiles({
    name: "empty.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(""),
  });
  await expect(page.getByRole("alert")).toContainText("This file could not be opened because it is empty.");
  await expect(page.locator("body")).not.toContainText("invalid parameters for");
});

test("QA1-014 a file cut short says so (the engine's stable file code reaches the notice)", async ({
  page,
}) => {
  await openWorkbench(page);
  await page.getByTestId("file-input").setInputFiles({
    name: "cut.dxf",
    mimeType: "application/dxf",
    // A drawing that stops in the middle of an object, with no end of file.
    buffer: Buffer.from(["0", "SECTION", "2", "ENTITIES", "0", "LINE", "8", "0", "10", ""].join("\n")),
  });
  await expect(page.getByRole("alert")).toContainText(
    "This file could not be opened because it ends too early",
  );
  await expect(page.locator("body")).not.toContainText("invalid parameters for");
});

test("QA1-015 an invalid entity in a DXF (NaN centre, negative radius) is not loaded into the drawing", async ({
  page,
}) => {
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
    // A valid circle and a circle with only a negative radius: the first stays, the second is counted.
    "0",
    "CIRCLE",
    "8",
    "0",
    "10",
    "1",
    "20",
    "2",
    "30",
    "0",
    "40",
    "5",
    "0",
    "CIRCLE",
    "8",
    "0",
    "10",
    "0",
    "20",
    "0",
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
  await expect.poll(() => entities(page)).toBe(1);
  // The open notice says what was left out, one count per reason.
  const notice = page.getByRole("status").filter({ hasText: "The drawing opened with warnings." });
  await expect(notice).toContainText(
    "1 object was not loaded: it has a coordinate, size or angle that is not a finite number.",
  );
  await expect(notice).toContainText("1 circle or arc was not loaded: it has a zero or negative radius.");
});

test("QA1-023 huge values are refused and Zoom Extents keeps working", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "circle 0,0 5");
  await expect.poll(() => entities(page)).toBe(1);
  // The values of the QA report: refused with a clear message, the drawing unchanged.
  await typeCommand(page, "circle 0,0 1e308");
  await expect(history(page)).toContainText("Coordinates must stay within ±1e12 drawing units");
  await page.keyboard.press("Escape");
  await typeCommand(page, "line 0,0 1e308,1e308");
  await expect(history(page)).toContainText("this object would reach 1e308");
  await page.keyboard.press("Escape");
  expect(await entities(page)).toBe(1);
  // Look elsewhere, then Zoom Extents comes back to the circle (it used to stay where it was).
  await zoomWindow(page, "1000,1000", "1200,1100");
  expect((await view(page)).cx).toBeGreaterThan(900);
  const overlays = page.getByTestId("canvas-overlays");
  const before = await overlays.getAttribute("data-view");
  await typeCommand(page, "zoom e");
  await expect(overlays).not.toHaveAttribute("data-view", before ?? "");
  const v = await view(page);
  expect(Math.abs(v.cx)).toBeLessThan(5);
  expect(Math.abs(v.cy)).toBeLessThan(5);
  expect(v.pixelSize).toBeGreaterThan(0);
  expect(v.pixelSize).toBeLessThan(0.5);
});

test("QA1-030 a hatch leaves a gap around the text inside its boundary", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "rectang 0,0 100,60");
  await expect.poll(() => entities(page)).toBe(1);
  // A room label 10 high starting at (30,25): its glyphs span about x 30..66, y 25..35.
  await typeCommand(page, "text 30,25 10 0");
  await typeCommand(page, "ROOM");
  await expect.poll(() => entities(page)).toBe(2);
  await typeCommand(page, "");
  await zoomWindow(page, "-10,-10", "110,70");
  // A solid fill makes the gap easy to see: picked inside the room, away from the label.
  await typeCommand(page, "hatch");
  await typeCommand(page, "SOLID");
  await typeCommand(page, "10,10");
  await expect(history(page)).toContainText("Analyzing the selected data");
  await typeCommand(page, "");
  await expect.poll(() => entities(page)).toBe(3);
  // Filled away from the label; empty in the margin left of and below the glyphs (the island); the
  // other side of the room filled again.
  await expect
    .poll(async () => {
      const [fill, left, below, beyond] = await lumaAt(page, [
        [10, 10],
        [29, 30],
        [48, 23.8],
        [90, 50],
      ]);
      return (fill ?? 0) > 150 && (left ?? 255) < 100 && (below ?? 255) < 100 && (beyond ?? 0) > 150;
    })
    .toBe(true);
});
