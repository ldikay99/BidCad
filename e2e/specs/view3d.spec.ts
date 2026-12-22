// The 3D way through: a floor plan becomes a model, it is turned, a chair is placed and given a finish,
// a small picture is rendered and the model is exported as GLB, with no console errors.
import { expect, type Page, test } from "@playwright/test";
import { canvas } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { commandLine, openWorkbench, typeCommand } from "../support/workbench.ts";

const RENDER_TIMEOUT_MS = 120_000;

/** A one-room house in millimetres: outer and inner face of its walls. */
async function drawPlan(page: Page): Promise<void> {
  await typeCommand(page, "insunits 4");
  await typeCommand(page, "-layer M A-WALL ");
  await typeCommand(page, "rectang 0,0 6000,4500");
  await typeCommand(page, "rectang 200,200 5800,4300");
  await typeCommand(page, "zoom e");
}

test("plan to furnished 3D, a render and a GLB", async ({ page }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));

  await openWorkbench(page);
  await drawPlan(page);

  await page.getByRole("button", { name: "3D from Plan" }).click();
  const fromPlan = page.getByRole("dialog", { name: "3D from Plan" });
  const create = fromPlan.getByRole("button", { name: "Create 3D model" });
  await expect(create).toBeEnabled({ timeout: 30_000 });
  await create.click();
  await expect(fromPlan).toBeHidden({ timeout: 30_000 });
  const mode = page.getByRole("group", { name: "View mode" }).first();
  await expect(mode.getByRole("button", { name: "3D view" })).toHaveAttribute("aria-pressed", "true");

  // Turning with the view cube.
  const cube = page.getByTestId("view-cube");
  await expect(cube).toBeVisible();
  const box = await cube.boundingBox();
  if (box === null) throw new Error("the view cube is not visible");
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 40, box.y + box.height / 2 + 10, { steps: 5 });
  await page.mouse.up();
  await cube.locator('[data-face="top"]').first().click();

  // A chair, placed with the engine's own prompt.
  await page.getByRole("button", { name: "Components" }).click();
  const components = page.getByRole("dialog", { name: "Components" });
  await components.getByRole("textbox", { name: "Search components" }).fill("dining chair");
  await components.locator('[data-component="chair.dining"]').click();
  await components.getByRole("button", { name: "Place in the drawing" }).click();
  const host = page.getByTestId("canvas-host");
  const surface = await canvas(page).boundingBox();
  if (surface === null) throw new Error("the canvas is not visible");
  const middle = { x: surface.x + surface.width / 2, y: surface.y + surface.height / 2 };
  const before = Number(await host.getAttribute("data-entities"));
  await page.mouse.move(middle.x, middle.y, { steps: 3 });
  await page.mouse.down();
  await page.mouse.up();
  await expect.poll(async () => Number(await host.getAttribute("data-entities"))).toBeGreaterThan(before);
  await commandLine(page).press("Escape");

  // Its finish: select everything placed last and apply a material.
  await components.getByRole("button", { name: "Close" }).click();
  await typeCommand(page, "selectall");
  await page.getByRole("button", { name: "Materials" }).click();
  const materials = page.getByRole("dialog", { name: "Materials" });
  const first = materials.locator("[data-material]").first();
  await first.click();
  await materials.getByRole("button", { name: "Apply to selection" }).click();
  await expect(materials.getByRole("status")).toContainText("applied");
  await materials.getByRole("button", { name: "Close" }).click();

  // A draft picture of 160 x 90.
  await page.getByRole("button", { name: "Render a picture" }).click();
  const render = page.getByRole("dialog", { name: "Render" });
  await render.getByRole("combobox", { name: "Size" }).click();
  await page.getByRole("option", { name: "Custom size" }).click();
  await render.getByLabel("Width (pixels)").fill("160");
  await render.getByLabel("Height (pixels)").fill("90");
  await render.getByRole("combobox", { name: "Quality" }).click();
  await page.getByRole("option", { name: "Draft" }).click();
  await render.getByRole("button", { name: "Render picture" }).click();
  await expect(render.getByRole("button", { name: "Download PNG" })).toBeVisible({
    timeout: RENDER_TIMEOUT_MS,
  });
  await expect(render.getByRole("list", { name: "Pictures" })).toContainText("160 × 90 pixels");
  await render.getByRole("button", { name: "Close" }).click();

  // GLB.
  await page.getByRole("button", { name: "Export the 3D model" }).click();
  const exporting = page.getByRole("dialog", { name: "Export 3D" });
  const download = page.waitForEvent("download");
  await exporting.getByRole("button", { name: "OK" }).click();
  expect((await download).suggestedFilename()).toMatch(/\.glb$/);

  expect(errors).toEqual([]);
});
