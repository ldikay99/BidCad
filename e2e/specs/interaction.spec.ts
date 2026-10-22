// Drafting interaction on the canvas, like a person: selection windows (press-and-drag and two
// clicks), crossing windows, Shift+click to remove, Esc to clear, dragging a grip to stretch a line,
// dynamic input (distance Tab angle Enter), F8 for ORTHO and Delete to erase the selection. Results
// are read from the Properties palette and the entity count the canvas host mirrors.
import { expect, type Page, test } from "@playwright/test";
import { canvas, clickAt, dragFrom, moveTo, properties } from "../support/canvas.ts";
import {
  canvasHost,
  commandLine,
  entities,
  history,
  openWorkbench,
  typeCommand,
} from "../support/workbench.ts";

/** Zooms to a window of the drawing and waits until the overlays know the new view. */
async function zoomWindow(page: Page, a: string, b: string): Promise<void> {
  const overlays = page.getByTestId("canvas-overlays");
  const before = await overlays.getAttribute("data-view");
  await typeCommand(page, `zoom w ${a} ${b}`);
  await expect(overlays).not.toHaveAttribute("data-view", before ?? "");
}

async function selected(page: Page, n: number): Promise<void> {
  await expect(properties(page)).toContainText(n === 1 ? "1 object selected" : `${n} objects selected`);
}

/** Esc on the canvas: at `Command:` it clears the selection. */
async function clearSelection(page: Page): Promise<void> {
  await canvas(page).focus();
  await page.keyboard.press("Escape");
  await selected(page, 0);
}

test("window, crossing, Shift+click and two-click windows select like the desktop", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "line 0,0 10,0 ");
  await typeCommand(page, "line 0,5 10,5 ");
  await typeCommand(page, "line 30,0 40,0 ");
  await expect.poll(() => entities(page)).toBe(3);
  await zoomWindow(page, "-10,-20", "50,25");
  await selected(page, 0);

  // Left to right: a window takes what lies entirely inside it.
  await dragFrom(page, [-2, -2], [12, 7]);
  await selected(page, 2);
  await clearSelection(page);

  // Right to left: a crossing window takes what it touches too.
  await dragFrom(page, [35, 2], [5, -2]);
  await selected(page, 2);

  // Shift+click removes an object from the selection.
  await page.keyboard.down("Shift");
  await clickAt(page, 37, 0);
  await page.keyboard.up("Shift");
  await selected(page, 1);
  await clearSelection(page);

  // Two clicks on empty space make a window as well.
  await clickAt(page, -2, -2);
  await clickAt(page, 12, 7);
  await selected(page, 2);
});

test("dragging a line's end grip stretches it", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "line 0,0 10,0 ");
  await expect.poll(() => entities(page)).toBe(1);
  await zoomWindow(page, "-5,-20", "45,20");
  await clickAt(page, 5, 0);
  await selected(page, 1);
  await expect(properties(page).getByLabel("Length")).toHaveValue("10");
  // Press on the end grip, drag, release: the grip goes where it is released (one undo step).
  await dragFrom(page, [10, 0], [20, 0]);
  await expect(history(page)).toContainText("** STRETCH **");
  await expect(properties(page).getByLabel("Length")).toHaveValue("20");
  // One undo takes the whole grip edit back (undo clears the selection; pick the line again).
  await typeCommand(page, "u");
  await selected(page, 0);
  await clickAt(page, 5, 0);
  await selected(page, 1);
  await expect(properties(page).getByLabel("Length")).toHaveValue("10");
});

test("dynamic input takes a distance, Tab, an angle and Enter", async ({ page }) => {
  await openWorkbench(page);
  await zoomWindow(page, "-5,-5", "15,15");
  await expect(page.getByRole("button", { name: "DYN" })).toHaveAttribute("aria-pressed", "true");
  await typeCommand(page, "line 0,0");
  await expect(history(page)).toContainText("Specify first point: 0,0");
  // The pointer over the drawing: the distance and angle fields show beside it.
  await moveTo(page, 6, 3);
  await expect(page.getByRole("textbox", { name: "Distance" })).toBeVisible();
  await page.keyboard.type("10");
  await expect(page.getByRole("textbox", { name: "Distance" })).toHaveValue("10");
  await page.keyboard.press("Tab");
  await page.keyboard.type("45");
  await page.keyboard.press("Enter");
  await expect(history(page)).toContainText("@10<45");
  await expect.poll(() => entities(page)).toBe(1);
  // Enter at the (empty) command line ends LINE.
  await commandLine(page).press("Enter");
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("Command:");
  await clickAt(page, 10 * Math.cos(Math.PI / 4) * 0.5, 10 * Math.sin(Math.PI / 4) * 0.5);
  await selected(page, 1);
  await expect(properties(page).getByLabel("Length")).toHaveValue("10");
  await expect(properties(page).getByLabel("Angle")).toHaveValue("45");
});

test("F8 toggles ORTHO and Delete erases the selection", async ({ page }) => {
  await openWorkbench(page);
  const ortho = page.getByRole("button", { name: "ORTHO" });
  const was = await ortho.getAttribute("aria-pressed");
  await canvas(page).focus();
  await page.keyboard.press("F8");
  await expect(ortho).not.toHaveAttribute("aria-pressed", was ?? "");
  await page.keyboard.press("F8");
  await expect(ortho).toHaveAttribute("aria-pressed", was ?? "");

  await typeCommand(page, "line 0,0 10,0 ");
  await expect.poll(() => entities(page)).toBe(1);
  await zoomWindow(page, "-5,-20", "15,20");
  await clickAt(page, 5, 0);
  await selected(page, 1);
  await canvas(page).focus();
  await page.keyboard.press("Delete");
  await expect.poll(() => entities(page)).toBe(0);
  await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready");
});
