// Storeys and checks: a person opens a house of several storeys, answers what the plan does not say, has
// the model built, changes the height of a storey and corrects what the check finds then.
import { fileURLToPath } from "node:url";
import { expect, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { DIALOG_LOADING_TIMEOUT_MS, openWorkbench, typeCommand } from "../support/workbench.ts";

/** A ground floor and a typical floor for two storeys, side by side, with no levels written. */
const HOUSE = fileURLToPath(new URL("../fixtures/storeys-house.dxf", import.meta.url));

/** Building a model of a whole house takes a while, longer on a busy machine. */
const BUILD_TIMEOUT = 90_000;

async function openPalette(page: Page) {
  await typeCommand(page, "storeys");
  const panel = page.getByRole("dialog", { name: "Storeys" });
  await expect(panel).toBeVisible({ timeout: DIALOG_LOADING_TIMEOUT_MS });
  return panel;
}

test("the storeys are decided, the model built, and a finding corrected", async ({ page }) => {
  test.setTimeout(300_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));

  await openWorkbench(page);
  await page.getByTestId("file-input").setInputFiles(HOUSE);
  await expect(page.getByRole("tab", { name: "storeys-house.dxf" })).toBeVisible();

  const panel = await openPalette(page);
  await expect(panel.getByText("1 question before building")).toBeVisible({
    timeout: DIALOG_LOADING_TIMEOUT_MS,
  });
  const list = panel.getByRole("list", { name: "Storeys from top to bottom" });
  await expect(list.locator("[data-storey-row]")).toHaveCount(2);

  // Nothing is built while the question is open.
  await panel.getByRole("button", { name: "Make the 3D model…" }).click();
  const fromPlan = page.getByRole("dialog", { name: "3D from Plan" });
  await expect(fromPlan.getByText(/Nothing is built meanwhile/).last()).toBeVisible({
    timeout: DIALOG_LOADING_TIMEOUT_MS,
  });
  await expect(fromPlan.getByRole("button", { name: "Create 3D model" })).toBeDisabled();
  await fromPlan.getByRole("button", { name: /^3\.00 m/ }).click();
  await expect(fromPlan.getByRole("button", { name: "Create 3D model" })).toBeEnabled({
    timeout: DIALOG_LOADING_TIMEOUT_MS,
  });
  await fromPlan.getByRole("button", { name: "Create 3D model" }).click();
  await expect(fromPlan).toBeHidden({ timeout: BUILD_TIMEOUT });

  // The palette is there again when the check found something; else it is asked for.
  const storeys = await openPalette(page);
  await storeys.getByRole("tab", { name: "Storeys" }).click();
  const ground = list.getByRole("button", { name: /^GROUND FLOOR/ });
  // The engine reads the plan again behind the build.
  await expect(ground).toContainText("3.00 m floor to floor", { timeout: BUILD_TIMEOUT });
  await ground.click();
  const height = list.getByRole("textbox", { name: "Floor to floor (m)" });
  await height.fill("3.4");
  await height.press("Enter");
  await expect(ground).toContainText("3.40 m floor to floor", { timeout: BUILD_TIMEOUT });
  await expect(storeys.getByText("The 3D model is not as the storeys are now.")).toBeVisible({
    timeout: BUILD_TIMEOUT,
  });

  await storeys.getByRole("tab", { name: /^Checks/ }).click();
  const outdated = storeys.locator('[data-finding="outdated"]');
  await expect(outdated).toBeVisible({ timeout: BUILD_TIMEOUT });
  await outdated.getByRole("button", { name: "Correct" }).click();
  await expect(outdated).toHaveCount(0, { timeout: BUILD_TIMEOUT });
  await expect(storeys.getByText("The 3D model is not as the storeys are now.")).toHaveCount(0, {
    timeout: BUILD_TIMEOUT,
  });

  expect(errors).toEqual([]);
});
