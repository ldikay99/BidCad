// The animation timeline: a person places the camera three times, moves a key, shapes how the camera goes, takes a
// change back, plays, and gets a one-second video, all without leaving the 3D view.
import { readFile } from "node:fs/promises";
import { expect, type Locator, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { openWorkbench, typeCommand } from "../support/workbench.ts";

/** Four walls, millimetres. */
async function drawHouse(page: Page): Promise<void> {
  await typeCommand(page, "insunits 4");
  await typeCommand(page, "polysolid 0,0 8000,0 8000,4000 0,4000 c");
}

const middle = async (l: Locator) => {
  const b = await l.boundingBox();
  if (b === null) throw new Error("not on the screen");
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

/** Turns the 3D view by dragging it, as a person does. */
async function turnView(page: Page, dx: number): Promise<void> {
  const at = await middle(page.locator("#bc-canvas"));
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  await page.mouse.move(at.x + dx / 2, at.y, { steps: 4 });
  await page.mouse.move(at.x + dx, at.y - 12, { steps: 4 });
  await page.mouse.up();
}

function imagesOfMp4(file: Buffer): number {
  const at = file.indexOf("stsz", 0, "latin1");
  return at < 0 ? 0 : file.readUInt32BE(at + 12);
}

test("an animation is made with keys on the timeline and becomes a video", async ({ page }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  await page.addInitScript(() => {
    Object.defineProperty(window, "showSaveFilePicker", { value: undefined });
  });
  await openWorkbench(page);
  await drawHouse(page);
  const mode = page.getByRole("group", { name: "View mode" }).first();
  await mode.getByRole("button", { name: "3D view" }).click();
  await expect(page.getByTestId("view-cube")).toBeVisible();
  await page.getByRole("button", { name: "Animation timeline" }).click();
  const line = page.getByRole("region", { name: "Timeline" });
  const key = (n: number, at = "") => line.getByRole("button", { name: new RegExp(`^Key ${n}, at ${at}`) });

  // Three keys, each from another place.
  await line.getByRole("button", { name: "Add the first key" }).click();
  await expect(key(1, "0:00")).toBeVisible({ timeout: 30_000 });
  await turnView(page, 160);
  await line.getByRole("button", { name: "Add the next key" }).click();
  await expect(key(2, "0:03")).toBeVisible({ timeout: 30_000 });
  await turnView(page, 160);
  await line.getByRole("button", { name: "Add the next key" }).click();
  await expect(key(3, "0:06")).toBeVisible({ timeout: 30_000 });
  // From outside its way is a line; the hint about it is told once.
  await line.getByRole("button", { name: /^You look through the camera/ }).click();
  await expect(page.getByText("Drag the line to change the way")).toBeVisible();
  await page.getByRole("button", { name: "Got it", exact: true }).last().click();
  await expect(page.getByText("Drag the line to change the way")).toHaveCount(0);
  await line.getByRole("button", { name: /^You see the camera from outside/ }).click();

  // The second is dragged to second two.
  const [one, two] = [await middle(key(1)), await middle(key(2))];
  await page.mouse.move(two.x, two.y);
  await page.mouse.down();
  await page.mouse.move(two.x - (two.x - one.x) / 3 + 2, two.y, { steps: 6 });
  await page.mouse.up();
  await expect(key(2, "0:02")).toBeVisible();
  await page.keyboard.press("Control+z");
  await expect(key(2, "0:03")).toBeVisible();
  await expect(key(3, "0:06")).toBeVisible();

  // How it goes to the next one: ready-made, and with the points of the curve.
  await key(2).click();
  await line.getByRole("button", { name: /^Way to the next key/ }).click();
  await page.getByRole("button", { name: "Soft both" }).click();
  await page.keyboard.press("Escape");
  await expect(line.getByRole("button", { name: /^Way to the next key/ })).toHaveAccessibleName(/Soft both/);
  await line.getByRole("button", { name: "Curves" }).click();
  const point = line.getByRole("slider", { name: "Start of the curve" });
  const from = await middle(point);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 20, from.y - 8, { steps: 4 });
  await page.mouse.up();
  await expect(line.getByRole("button", { name: /^Way to the next key/ })).toHaveAccessibleName(/Own curve/);
  await page.keyboard.press("Control+z");
  await expect(line.getByRole("button", { name: /^Way to the next key/ })).toHaveAccessibleName(/Soft both/);
  await line.getByRole("button", { name: "Keys", exact: true }).click();

  // Played from the start, and put at a moment.
  const head = line.getByRole("slider", { name: "Playhead" });
  const now = async () => Number(await head.getAttribute("aria-valuenow"));
  await head.focus();
  await page.keyboard.press("Home");
  await expect.poll(now).toBe(0);
  await page.keyboard.press("Space");
  await expect.poll(now, { timeout: 20_000 }).toBeGreaterThan(0.3);
  await page.keyboard.press("Space");
  await line.getByRole("textbox", { name: /^Moment/ }).fill("4.5");
  await page.keyboard.press("Enter");
  await expect.poll(now).toBe(4.5);

  // One second of it: the last two keys go, and the one left comes near.
  await key(3).click();
  await page.keyboard.press("Delete");
  await expect(key(3)).toHaveCount(0);
  await key(2).click();
  await line.getByLabel("Time", { exact: true }).fill("1");
  await page.keyboard.press("Enter");
  await expect(key(2, "0:01")).toBeVisible();
  await line.getByRole("button", { name: "Video", exact: true }).click();
  await page.getByRole("combobox", { name: "Size" }).click();
  await page.getByRole("option", { name: /^720p/ }).click();
  await page.getByRole("combobox", { name: "Images a second" }).click();
  await page.getByRole("option", { name: "24" }).click();
  await expect(page.getByTestId("video-summary")).toContainText("1280 × 720 pixels, 24 images");
  const start = page.getByRole("button", { name: "Export the video" });
  await expect(start).toBeEnabled({ timeout: 20_000 });
  await start.click();
  const card = page.getByRole("list", { name: "Videos" });
  await expect(card.getByRole("button", { name: "Download" })).toBeVisible({ timeout: 150_000 });
  const saving = page.waitForEvent("download");
  await card.getByRole("button", { name: "Download" }).click();
  const file = await saving;
  const bytes = await readFile(await file.path());
  if (file.suggestedFilename().endsWith(".mp4")) expect(imagesOfMp4(bytes)).toBe(24);
  else expect(bytes.readUInt32BE(0)).toBe(0x1a45dfa3);
  expect(errors).toEqual([]);
});
