// The four ways to look at the model, beside the plan and alone, used the way anyone would. The browsers of
// these tests have no graphics card, so the realistic picture comes from the processor.
// BIDCAD_MODE_SHOTS=<folder> keeps the pictures to look at.
import { expect as base, type Page, test } from "@playwright/test";
import { canvas, moveTo } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { canvasHost, openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 60_000 });
const SHOTS = process.env.BIDCAD_MODE_SHOTS;
const errors: string[] = [];

test.beforeEach(({ page }) => {
  test.setTimeout(480_000);
  errors.length = 0;
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
});
test.afterEach(() => {
  expect(errors).toEqual([]);
});

const mode = (page: Page, name: string) =>
  page.getByRole("radiogroup", { name: "3D view mode" }).getByRole("radio", { name });
const live = (page: Page) => page.getByTestId("live-status");
const showAs = (page: Page, name: string) =>
  page.getByRole("group", { name: "View mode" }).first().getByRole("button", { name }).click();

/** The plan's half, or the model's, without what the interface draws over it. */
async function picture(page: Page, half: "plan" | "model"): Promise<string> {
  const model = await page.getByTestId("view3d-overlay").boundingBox();
  const all = await canvas(page).boundingBox();
  if (model === null || all === null) throw new Error("the view must show");
  const clip = half === "model" ? model : { ...all, width: model.x - all.x - 12 };
  const shot = await page.screenshot({
    clip,
    style:
      "[data-testid=view3d-overlay] > *, [data-testid=canvas-overlays], [data-testid=split-divider], [data-testid=half-in-use] { visibility: hidden !important } * { transition: none !important }",
  });
  return shot.toString("base64");
}

/** The picture once nothing changes any more. */
async function still(page: Page, half: "plan" | "model"): Promise<string> {
  let last = "";
  await expect
    .poll(
      async () => {
        const now = await picture(page, half);
        const same = now === last;
        last = now;
        return same;
      },
      { intervals: [300] },
    )
    .toBe(true);
  return last;
}

async function keep(page: Page, name: string): Promise<void> {
  if (SHOTS !== undefined) await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

/** Four walls in metres beside their plan. */
async function openWalls(page: Page): Promise<void> {
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "gridmode 0");
  for (const w of ["0,0 6,0", "6,0 6,4", "6,4 0,4", "0,4 0,0"]) {
    await typeCommand(page, `wall ${w} `);
    await page.keyboard.press("Escape");
  }
  await expect(canvasHost(page)).toHaveAttribute("data-entities", "4");
  await typeCommand(page, "zoom e");
  await showAs(page, "Plan and 3D side by side");
  await expect(page.getByTestId("view-cube")).toBeVisible();
  await expect(page.getByTestId("loading")).toHaveCount(0);
  const hints = page.getByRole("region", { name: "How to move in 3D" });
  if (await hints.isVisible()) await hints.getByRole("button", { name: "Got it" }).click();
  await moveTo(page, 3, 2);
}

test("each mode looks different, the plan beside it does not, and the choice is remembered", async ({
  page,
}) => {
  await openWalls(page);
  await expect(mode(page, "Materials")).toBeChecked();
  const plan = await still(page, "plan");
  const looks = [await still(page, "model")];
  await keep(page, "materials");
  for (const name of ["Solid", "Wireframe"]) {
    await mode(page, name).click();
    await expect(mode(page, name)).toBeChecked();
    await moveTo(page, 3, 2);
    looks.push(await still(page, "model"));
    await keep(page, name.toLowerCase());
  }
  await page.getByRole("button", { name: "Visual style" }).click();
  await page.getByRole("radio", { name: "Hidden lines gone" }).click();
  await moveTo(page, 3, 2);
  await expect.poll(() => picture(page, "model")).not.toBe(looks.at(-1));
  looks.push(await still(page, "model"));
  await keep(page, "wireframe-hidden-gone");
  expect(new Set(looks).size).toBe(4);
  expect(await still(page, "plan")).toBe(plan);

  // The command does the same, and the next visit starts with it.
  await typeCommand(page, "view3d.mode solid");
  await expect(mode(page, "Solid")).toBeChecked();
  await typeCommand(page, "view3d.mode wireframe");
  await expect(mode(page, "Wireframe")).toBeChecked();
  await page.reload();
  await page
    .getByRole("button", { name: /Restore|Recover/ })
    .first()
    .click();
  await expect(canvasHost(page)).toHaveAttribute("data-entities", "4");
  await expect(mode(page, "Wireframe")).toBeChecked();
  await moveTo(page, 3, 2);
  await expect.poll(async () => (await still(page, "model")) === looks.at(-1)).toBe(true);
});

test("the realistic picture is made while the view rests, and starts again with every change", async ({
  page,
}) => {
  await openWalls(page);
  const drawn = await still(page, "model");
  await mode(page, "Rendered").click();
  await expect(live(page)).toBeVisible();
  await expect(page.getByText(/The processor makes it/)).toBeVisible();
  await expect.poll(async () => Number(await live(page).getAttribute("data-samples"))).toBeGreaterThan(0);
  await expect.poll(() => picture(page, "model")).not.toBe(drawn);
  await keep(page, "rendered-first");

  // Turning the model shows it drawn at once; then the picture is made again.
  const box = await page.getByTestId("view3d-overlay").boundingBox();
  if (box === null) throw new Error("no 3D view");
  const [x, y] = [box.x + box.width * 0.3, box.y + box.height * 0.3];
  await page.mouse.move(x, y);
  await page.mouse.down({ button: "middle" });
  await page.mouse.move(x + 60, y + 10, { steps: 4 });
  await expect(live(page)).toHaveAttribute("data-samples", "0");
  await page.mouse.up({ button: "middle" });
  await expect.poll(async () => Number(await live(page).getAttribute("data-samples"))).toBeGreaterThan(0);

  // So does a change of the model, and undoing it.
  await typeCommand(page, "wall 0,2 6,2 ");
  await page.keyboard.press("Escape");
  await expect(live(page)).toHaveAttribute("data-samples", "0");
  await expect(live(page)).toHaveAttribute("data-phase", "done", { timeout: 200_000 });
  await keep(page, "rendered-done");
  const finished = await still(page, "model");
  await typeCommand(page, "u");
  await expect.poll(() => picture(page, "model")).not.toBe(finished);
  await expect.poll(async () => Number(await live(page).getAttribute("data-samples"))).toBeGreaterThan(0);

  // A sheet and back, another size, another mode.
  await page.getByRole("tab", { name: "Layout1" }).click();
  await expect(live(page)).toHaveCount(0);
  await page.getByRole("tab", { name: "Model" }).click();
  await expect(live(page)).toBeVisible();
  await page.setViewportSize({ width: 1200, height: 800 });
  await expect.poll(async () => Number(await live(page).getAttribute("data-samples"))).toBeGreaterThan(0);
  await showAs(page, "3D view");
  await expect.poll(async () => Number(await live(page).getAttribute("data-samples"))).toBeGreaterThan(0);
  await keep(page, "rendered-alone");
  await mode(page, "Materials").click();
  await expect(live(page)).toHaveCount(0);
});
