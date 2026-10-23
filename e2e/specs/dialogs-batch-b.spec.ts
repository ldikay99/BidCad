// The batch B dialogs against the real engine in the production bundle: a hatch picked inside a rectangle, a
// block made at the command line and placed by the Insert dialog, Quick Select on the circles, and Find and
// Replace on a text.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { canvas, clickAt, properties } from "../support/canvas.ts";
import { entities, openWorkbench, typeCommand } from "../support/workbench.ts";

const dialog = (page: Page, name: string): Locator => page.getByRole("dialog", { name });

async function openFromMenu(page: Page, path: readonly string[], title: string): Promise<Locator> {
  const [menu, ...items] = path;
  if (menu === undefined) throw new Error("empty menu path");
  await page.getByRole("menubar").getByRole("menuitem", { name: menu, exact: true }).click();
  for (const item of items) await page.getByRole("menuitem", { name: item, exact: true }).click();
  const opened = dialog(page, title);
  await expect(opened).toBeVisible();
  // The dialog is built again once the engine has answered with the drawing's values.
  await expect(page.getByText("Loading…")).toHaveCount(0);
  return dialog(page, title);
}

/** Zooms to a window of the drawing and waits until the overlays know the new view. */
async function zoomWindow(page: Page, a: string, b: string): Promise<void> {
  const overlays = page.getByTestId("canvas-overlays");
  const before = await overlays.getAttribute("data-view");
  await typeCommand(page, `zoom w ${a} ${b}`);
  await expect(overlays).not.toHaveAttribute("data-view", before ?? "");
}

test("Hatch: a point picked inside a rectangle applies the pattern and adds one object", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "rectang 0,0 100,60");
  await expect.poll(() => entities(page)).toBe(1);
  await zoomWindow(page, "-20,-20", "120,80");

  const hatch = await openFromMenu(page, ["Draw", "Hatch..."], "Hatch and Gradient");
  await expect(hatch.getByRole("radio", { name: "ANSI31" })).toBeChecked();
  await hatch.getByRole("button", { name: "Pick points" }).click();
  const bar = page.getByRole("region", { name: "Pick in the drawing" });
  await expect(bar).toBeVisible();
  await expect(hatch).toBeHidden();
  await clickAt(page, 50, 30);
  await expect(bar).toContainText("1 point picked");
  await bar.getByRole("button", { name: "Done" }).click();
  await expect(hatch).toBeVisible();
  await expect(hatch).toContainText("1 point and 0 objects");
  await hatch.getByRole("button", { name: "OK" }).click();
  await expect(hatch).toBeHidden();
  await expect.poll(() => entities(page)).toBe(2);

  // Select everything: the rectangle and the hatch the dialog made.
  await canvas(page).focus();
  await page.keyboard.press("Control+A");
  await expect(properties(page)).toContainText("2 objects selected");
  await expect(properties(page)).toContainText("Hatch (1)");
});

test("Insert: a block made at the command line is placed by the Insert dialog", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "circle 0,0 5");
  await expect.poll(() => entities(page)).toBe(1);
  // The block name takes free text (spaces are letters in it), so each answer goes on its own line.
  await typeCommand(page, "block");
  await typeCommand(page, "pin");
  await typeCommand(page, "0,0");
  await typeCommand(page, "l ");
  await expect.poll(() => entities(page)).toBe(1);

  const insert = await openFromMenu(page, ["Insert", "Block..."], "Insert Block");
  const list = insert.getByRole("listbox", { name: "Blocks" });
  await expect(list.getByRole("option")).toHaveText(["pin"]);
  await insert
    .getByRole("group", { name: "Insertion point coordinates" })
    .getByRole("textbox", { name: "X" })
    .fill("40");
  await insert
    .getByRole("group", { name: "Insertion point coordinates" })
    .getByRole("textbox", { name: "Y" })
    .fill("10");
  await insert.getByRole("button", { name: "OK" }).click();
  await expect(insert).toBeHidden();
  await expect.poll(() => entities(page)).toBe(2);
});

test("Quick Select: the circles of the drawing become the selection", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "circle 0,0 5");
  await typeCommand(page, "circle 20,0 5");
  await typeCommand(page, "line 0,20 30,20 ");
  await expect.poll(() => entities(page)).toBe(3);

  const quick = await openFromMenu(page, ["Edit", "Quick Select..."], "Quick Select");
  await quick.getByRole("combobox", { name: "Object type" }).click();
  await page.getByRole("option", { name: "Circle (2)" }).click();
  await quick.getByRole("button", { name: "OK" }).click();
  await expect(quick).toBeHidden();
  await expect(properties(page)).toContainText("2 objects selected");
  await expect(properties(page)).toContainText("Circle (2)");
});

test("Find and Replace: Replace All changes a text in the drawing", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "text 0,0 2.5 0");
  await typeCommand(page, "Main door");
  await expect.poll(() => entities(page)).toBe(1);

  const find = await openFromMenu(page, ["Edit", "Find..."], "Find and Replace");
  await find.getByRole("textbox", { name: "Find what" }).fill("door");
  await find.getByRole("textbox", { name: "Replace with" }).fill("gate");
  await find.getByRole("button", { name: "Replace All" }).click();
  await expect(find).toContainText("1 replacement in 1 object");

  // The text now reads "Main gate": searching for the new word finds it, the old one is gone.
  await find.getByRole("textbox", { name: "Find what" }).fill("gate");
  await find.getByRole("button", { name: "Find", exact: true }).click();
  await expect(find).toContainText("1 match in 1 object");
  await find.getByRole("textbox", { name: "Find what" }).fill("door");
  await find.getByRole("button", { name: "Find", exact: true }).click();
  await expect(find).toContainText("No match for door.");
  await find.getByRole("button", { name: "Close" }).click();
  await expect(find).toBeHidden();
});
