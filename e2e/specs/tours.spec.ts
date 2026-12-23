// Camera tours: a person has one made of a small house, plays and scrubs it, records a walk, and gets a video
// file whose images are counted.
import { readFile } from "node:fs/promises";
import { expect, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

/** Four walls, millimetres. */
async function drawHouse(page: Page): Promise<void> {
  await typeCommand(page, "insunits 4");
  await typeCommand(page, "polysolid 0,0 8000,0 8000,4000 0,4000 c");
}

/** The number of images of an MP4 file: the sample count of its `stsz` box. */
function imagesOfMp4(file: Buffer): number {
  const at = file.indexOf("stsz", 0, "latin1");
  return at < 0 ? 0 : file.readUInt32BE(at + 12);
}

test("a tour is made, played, scrubbed and exported as a video", async ({ page }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  // Files are downloaded, as in browsers that cannot write to the disk.
  await page.addInitScript(() => {
    Object.defineProperty(window, "showSaveFilePicker", { value: undefined });
  });

  await openWorkbench(page);
  await drawHouse(page);
  const mode = page.getByRole("group", { name: "View mode" }).first();
  await mode.getByRole("button", { name: "3D view" }).click();
  await expect(page.getByTestId("view-cube")).toBeVisible();

  await page.getByRole("button", { name: "Camera tours and videos" }).click();
  const tours = page.getByRole("dialog", { name: "Camera Tours" });
  await expect(tours.getByText(/There are no tours yet/)).toBeVisible();
  // Without rooms it says so.
  await tours.getByRole("button", { name: "Through the rooms" }).click();
  await expect(tours.getByRole("alert")).toContainText("no rooms");
  await tours.getByRole("button", { name: "Around the building" }).click();
  await expect(tours.getByRole("list", { name: "Stops" })).toBeVisible({ timeout: 30_000 });
  await expect(tours.getByText("Nothing is in the way of the camera.")).toBeVisible({ timeout: 30_000 });

  // Played, paused, and moved by keyboard.
  const moment = tours.getByRole("slider", { name: "Moment of the tour" });
  await tours.getByRole("button", { name: "Play" }).click();
  await expect
    .poll(async () => Number(await moment.getAttribute("aria-valuenow")), { timeout: 20_000 })
    .toBeGreaterThan(0.3);
  await tours.getByRole("button", { name: "Pause" }).click();
  await moment.focus();
  await page.keyboard.press("Home");
  await expect
    .poll(async () => Number(await moment.getAttribute("aria-valuenow")), { timeout: 20_000 })
    .toBe(0);

  // It goes on while the plan opens beside it.
  const now = async () => Number(await moment.getAttribute("aria-valuenow"));
  await tours.getByRole("button", { name: "Play" }).click();
  await expect.poll(now, { timeout: 20_000 }).toBeGreaterThan(0.1);
  await mode.getByRole("button", { name: "Plan and 3D side by side" }).click();
  await expect(page.getByTestId("half-in-use")).toBeVisible();
  const then = await now();
  await expect.poll(now, { timeout: 20_000 }).toBeGreaterThan(then + 0.3);
  await tours.getByRole("button", { name: "Pause" }).click();
  await mode.getByRole("button", { name: "3D view" }).click();
  await expect(page.getByTestId("half-in-use")).toHaveCount(0);

  // One typed at the command line, of two seconds, for a short video.
  await typeCommand(page, "model3d.tour.orbit");
  await typeCommand(page, "2");
  await typeCommand(page, "Short");
  await tours.getByRole("combobox", { name: "Tour" }).click();
  await page.getByRole("option", { name: /^Short/ }).click();
  await expect(moment).toHaveAttribute("aria-valuemax", "2");
  await tours.getByRole("button", { name: "Make a video" }).click();
  await tours.getByRole("combobox", { name: "Size" }).click();
  await page.getByRole("option", { name: /^720p/ }).click();
  await tours.getByRole("combobox", { name: "Images a second" }).click();
  await page.getByRole("option", { name: "24" }).click();
  await expect(tours.getByTestId("video-summary")).toContainText("1280 × 720 pixels, 48 images");
  // A few images are really made to say how long it takes on this computer.
  await expect(tours.getByTestId("video-summary")).toContainText(/About .+ to make/, { timeout: 120_000 });
  const start = tours.getByRole("button", { name: "Export the video" });
  await expect(start).toBeEnabled({ timeout: 20_000 });
  await start.click();
  const card = tours.getByRole("list", { name: "Videos" });
  await expect(card.getByRole("button", { name: "Download" })).toBeVisible({ timeout: 150_000 });
  await expect(card).toContainText("1280 × 720, 48 images");
  const saving = page.waitForEvent("download");
  await card.getByRole("button", { name: "Download" }).click();
  const file = await saving;
  const bytes = await readFile(await file.path());
  expect(bytes.length).toBeGreaterThan(2000);
  if (file.suggestedFilename().endsWith(".mp4")) expect(imagesOfMp4(bytes)).toBe(48);
  else expect(bytes.readUInt32BE(0)).toBe(0x1a45dfa3);

  // Undo takes both tours back.
  await typeCommand(page, "u");
  await typeCommand(page, "u");
  await expect(tours.getByText(/There are no tours yet/)).toBeVisible();
  expect(errors).toEqual([]);
});
