// The plan and the 3D view side by side, used the way anyone would: real pointer events in both halves,
// and pictures of each. BIDCAD_SPLIT_SHOTS=<folder> keeps the pictures to look at.
import { expect as base, type Page, test } from "@playwright/test";
import { canvas, clickAt, moveTo, screenPoint } from "../support/canvas.ts";
import { isConsoleError } from "../support/console.ts";
import { canvasHost, commandLine, openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 30_000 });

const SHOTS = process.env.BIDCAD_SPLIT_SHOTS;

const errors: string[] = [];

test.beforeEach(({ page }) => {
  test.setTimeout(240_000);
  errors.length = 0;
  page.on("console", (m) => {
    if (isConsoleError(m)) errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(e.message));
  return countUnfinished(page);
});

test.afterEach(() => {
  expect(errors).toEqual([]);
});

/** Remembers how many meshes and images of the 3D view are still to come, from what the engine says of its frames. */
async function countUnfinished(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const Original = window.Worker;
    window.Worker = class extends Original {
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options);
        this.addEventListener("message", ({ data }) => {
          if (data?.type === "frame" && data.view3d)
            Object.assign(window, { unfinished3d: data.view3d.waiting });
        });
      }
    };
  });
}

/**
 * The 3D view has its best images. They come after "loading", a little in each frame, and change the
 * picture once more: until then two pictures in a row can be alike and still not the last.
 */
const complete = (page: Page) =>
  expect.poll(() => page.evaluate(() => Reflect.get(window, "unfinished3d"))).toBe(0);

const mark = (page: Page) => page.getByTestId("half-in-use");
const divider = (page: Page) => page.getByRole("separator", { name: "Divide the plan and the 3D view" });
const switchTo = (page: Page, name: string) =>
  page.getByRole("group", { name: "View mode" }).first().getByRole("button", { name }).click();
const cameraOf = (page: Page) => page.getByTestId("view-cube").getAttribute("data-camera");

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The halves on the page: the 3D view's controls lie over its own, the plan has the rest. */
async function halves(page: Page): Promise<{ plan: Box; model: Box }> {
  const model = await page.getByTestId("view3d-overlay").boundingBox();
  const line = await page.getByTestId("split-divider").boundingBox();
  const all = await canvas(page).boundingBox();
  if (model === null || line === null || all === null) throw new Error("both halves must show");
  const stacked = line.width > line.height;
  const plan = stacked
    ? {
        ...model,
        y: model.y > line.y ? all.y : line.y + line.height,
        height: all.height - model.height - line.height,
      }
    : {
        ...model,
        x: model.x > line.x ? all.x : line.x + line.width,
        width: all.width - model.width - line.width,
      };
  return { plan, model };
}

/** A picture of a half without what the interface draws over it. */
async function picture(page: Page, half: "plan" | "model"): Promise<string> {
  const clip = (await halves(page))[half];
  const shot = await page.screenshot({
    clip,
    style:
      "[data-testid=view3d-overlay] > *, [data-testid=canvas-overlays], [data-testid=split-divider], [data-testid=half-in-use] { visibility: hidden !important } * { transition: none !important }",
  });
  return shot.toString("base64");
}

/** The pictures of both halves once nothing changes any more. */
async function still(page: Page): Promise<{ plan: string; model: string }> {
  await complete(page);
  let last = { plan: "", model: "" };
  await expect
    .poll(
      async () => {
        const now = { plan: await picture(page, "plan"), model: await picture(page, "model") };
        const same = now.plan === last.plan && now.model === last.model;
        last = now;
        return same;
      },
      { intervals: [300] },
    )
    .toBe(true);
  return last;
}

/**
 * The greatest difference of one colour of one pixel between two pictures, of 255. A first picture may be
 * taken before the walls have the last of their texture, which changes it by 2 at most: nobody sees that.
 */
function difference(page: Page, a: string, b: string): Promise<number> {
  return page.evaluate(
    async (pictures) => {
      const [x, y] = await Promise.all(
        pictures.map(async (base64) => {
          const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
          const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
          const context = new OffscreenCanvas(image.width, image.height).getContext("2d");
          context?.drawImage(image, 0, 0);
          return context?.getImageData(0, 0, image.width, image.height).data;
        }),
      );
      if (x === undefined || y === undefined || x.length !== y.length) return 255;
      return x.reduce((most, v, i) => Math.max(most, Math.abs(v - (y[i] ?? 0))), 0);
    },
    [a, b],
  );
}

async function keep(page: Page, name: string): Promise<void> {
  if (SHOTS === undefined) return;
  // What the pictures of the halves hid is fading in again.
  await page.evaluate(() =>
    Promise.all(document.getAnimations().map((a) => a.finished.catch(() => undefined))),
  );
  await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

/** Four walls in metres, seen from above, and the 3D view beside them. */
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
  await switchTo(page, "Plan and 3D side by side");
  await expect(mark(page)).toHaveAttribute("data-half", "plan");
  await expect(page.getByTestId("view-cube")).toBeVisible();
  await expect(page.getByTestId("loading")).toHaveCount(0);
  const hints = page.getByRole("region", { name: "How to move in 3D" });
  if (await hints.isVisible()) await hints.getByRole("button", { name: "Got it" }).click();
}

test("a wall moved in the plan moves in the 3D view beside it", async ({ page }) => {
  await openWalls(page);
  await moveTo(page, 3, 2);
  const start = await still(page);
  await keep(page, "dark-wide");

  // Pointing at a wall in the plan marks it in 3D too; choosing it as well.
  await moveTo(page, 3, 4);
  await expect.poll(() => picture(page, "model")).not.toBe(start.model);
  await clickAt(page, 3, 4);
  await expect(page.getByTestId("properties-summary").or(page.getByText("Wall").first())).toBeVisible();
  await keep(page, "dark-wide-selected");
  await typeCommand(page, "move 0,0 0,2");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await moveTo(page, 3, 2);
  const moved = await still(page);
  expect(moved.plan).not.toBe(start.plan);
  expect(moved.model).not.toBe(start.model);
  await keep(page, "dark-wide-moved");

  // Undone in one step: both are what they were.
  await typeCommand(page, "u");
  await moveTo(page, 3, 2);
  await expect
    .poll(async () => difference(page, (await still(page)).model, start.model))
    .toBeLessThanOrEqual(3);
  expect(await difference(page, moved.model, start.model)).toBeGreaterThan(30);
});

/** An expression goes in whole: typed, its spaces would submit it word by word. */
async function pasteCommand(page: Page, text: string): Promise<void> {
  await commandLine(page).fill(text);
  await page.keyboard.press("Enter");
}

test("a model made from the plan follows it live beside it", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "insunits 6");
  await typeCommand(page, "gridmode 0");
  // A house and a shed beside it, each as two outlines, the way anybody draws a plan.
  for (const r of ["0,0 9,7", "0.2,0.2 8.8,6.8"]) await typeCommand(page, `rectang ${r}`);
  // The model will lie over the plan: remember which outlines are the shed that was drawn.
  await typeCommand(page, "rectang 12,0 16,4");
  await pasteCommand(page, "(setq outside (entlast))");
  await typeCommand(page, "rectang 12.2,0.2 15.8,3.8");
  await pasteCommand(page, "(setq inside (entlast))");
  await expect(canvasHost(page)).toHaveAttribute("data-entities", "4");
  await typeCommand(page, "zoom e");
  await switchTo(page, "Plan and 3D side by side");
  await page.getByRole("button", { name: "3D from Plan" }).first().click();
  const panel = page.getByRole("dialog", { name: "3D from Plan" });
  await panel.getByRole("button", { name: "Create 3D model" }).click();
  await expect(panel).toBeHidden();
  // The model is made beside the plan, not instead of it.
  await expect(divider(page)).toBeVisible();
  await typeCommand(page, "model3d.follow on");
  const hints = page.getByRole("region", { name: "How to move in 3D" });
  await hints.getByRole("button", { name: "Got it" }).click();
  await moveTo(page, 4.5, 1.5);
  const start = await still(page);
  await keep(page, "follow-before");
  await pasteCommand(page, '(command "move" outside inside "" "0,0" "0,3")');
  await moveTo(page, 4.5, 1.5);
  await expect.poll(() => picture(page, "model")).not.toBe(start.model);
  const moved = await still(page);
  expect(moved.plan).not.toBe(start.plan);
  await keep(page, "follow-after");
  await typeCommand(page, "u");
  await moveTo(page, 4.5, 1.5);
  await expect
    .poll(async () => difference(page, (await still(page)).model, start.model))
    .toBeLessThanOrEqual(3);
  expect(await difference(page, moved.model, start.model)).toBeGreaterThan(30);
});

test("each half has its own pointer, wheel and camera", async ({ page }) => {
  await openWalls(page);
  const { model } = await halves(page);
  const at = { x: model.x + model.width * 0.3, y: model.y + model.height * 0.2 };
  await moveTo(page, 3, 2);
  const start = await still(page);
  const camera = await cameraOf(page);

  // A line begun in the plan goes on there while the model is turned and zoomed.
  await typeCommand(page, "line");
  await clickAt(page, 1, 1);
  await page.mouse.move(at.x, at.y);
  await page.mouse.down({ button: "middle" });
  await page.mouse.move(at.x + 90, at.y + 30, { steps: 5 });
  // Ends over the plan: still the model's.
  const p = await screenPoint(page, 3, 2);
  await page.mouse.move(p.x, p.y, { steps: 5 });
  await page.mouse.up({ button: "middle" });
  await expect.poll(() => cameraOf(page)).not.toBe(camera);
  await expect(mark(page)).toHaveAttribute("data-half", "plan");
  await clickAt(page, 5, 1);
  await page.keyboard.press("Enter");
  await expect(canvasHost(page)).toHaveAttribute("data-entities", "5");

  // The wheel zooms what is under it.
  const plan = await page.getByTestId("canvas-overlays").getAttribute("data-view");
  const turned = await cameraOf(page);
  await page.mouse.move(at.x, at.y);
  await page.mouse.wheel(0, -240);
  await expect.poll(() => cameraOf(page)).not.toBe(turned);
  expect(await page.getByTestId("canvas-overlays").getAttribute("data-view")).toBe(plan);
  await moveTo(page, 3, 2);
  await page.mouse.wheel(0, -240);
  await expect.poll(() => page.getByTestId("canvas-overlays").getAttribute("data-view")).not.toBe(plan);
  expect((await still(page)).plan).not.toBe(start.plan);

  // A press takes the keyboard to that half.
  await page.mouse.click(at.x, at.y);
  await expect(mark(page)).toHaveAttribute("data-half", "model");
  const before = await cameraOf(page);
  await page.keyboard.press("ArrowLeft");
  await expect.poll(() => cameraOf(page)).not.toBe(before);
  await clickAt(page, 3, 2);
  await expect(mark(page)).toHaveAttribute("data-half", "plan");
});

test("the divider moves with the mouse and the keys and is remembered", async ({ page }) => {
  await openWalls(page);
  const width = async () => (await halves(page)).plan.width;
  const start = await width();
  expect(Math.abs(start - (await halves(page)).model.width)).toBeLessThanOrEqual(1);
  const line = await divider(page).boundingBox();
  if (line === null) throw new Error("no divider");
  const y = line.y + 60;
  await page.mouse.move(line.x + 3, y);
  await page.mouse.down();
  await page.mouse.move(line.x + 103, y, { steps: 10 });
  await page.mouse.up();
  await expect.poll(width).toBeCloseTo(start + 100, -1);
  await divider(page).focus();
  await page.keyboard.press("ArrowLeft");
  await expect.poll(width).toBeLessThan(start + 97);
  const kept = await width();

  // F4 leaves and comes back, the sides swap, and a new page starts with the same division.
  await page.keyboard.press("F4");
  await expect(divider(page)).toHaveCount(0);
  await page.keyboard.press("F4");
  await expect.poll(width).toBeCloseTo(kept, 0);
  await page.getByRole("button", { name: "Swap the plan and the 3D view" }).click();
  await expect.poll(async () => (await halves(page)).model.x < (await halves(page)).plan.x).toBe(true);
  await still(page);
  await keep(page, "dark-swapped");
  // The plan still answers where it is.
  await clickAt(page, 3, 4);
  await expect(mark(page)).toHaveAttribute("data-half", "plan");

  // The page is loaded again: the drawing and both views come back.
  await page.reload();
  await page
    .getByRole("button", { name: /Restore|Recover/ })
    .first()
    .click();
  await expect(canvasHost(page)).toHaveAttribute("data-entities", "4");
  await expect.poll(async () => (await halves(page)).model.x < (await halves(page)).plan.x).toBe(true);
  await expect.poll(width).toBeCloseTo(kept, 0);

  await divider(page).dblclick({ position: { x: 3, y: 60 } });
  await expect.poll(width).toBeCloseTo(start, 0);
});

test("narrow windows put one above the other, small ones say why not", async ({ page }) => {
  await openWalls(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect.poll(async () => (await halves(page)).plan.y < (await halves(page)).model.y).toBe(true);
  await still(page);
  await keep(page, "dark-phone");
  const { plan, model } = await halves(page);
  expect(plan.width).toBe(model.width);
  expect(Math.min(plan.height, model.height)).toBeGreaterThanOrEqual(199);
  await clickAt(page, 3, 4);

  await page.setViewportSize({ width: 390, height: 430 });
  await expect(divider(page)).toHaveCount(0);
  await expect(
    page.getByRole("status").filter({ hasText: "too small", visible: true }).first(),
  ).toBeVisible();
  await keep(page, "dark-too-small");
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(divider(page)).toBeVisible();
  await still(page);
});

test("comes and goes in the middle of a command, and stays with its drawing", async ({ page }) => {
  await openWalls(page);
  await typeCommand(page, "line");
  await clickAt(page, 1, 1);
  await page.keyboard.press("F4");
  await expect(divider(page)).toHaveCount(0);
  await clickAt(page, 5, 1);
  await page.keyboard.press("F4");
  await expect(divider(page)).toBeVisible();
  await clickAt(page, 5, 3);
  await page.keyboard.press("Enter");
  await expect(canvasHost(page)).toHaveAttribute("data-entities", "6");
  // A sheet, then the model again.
  await page.getByRole("tab", { name: "Layout1" }).click();
  await expect(divider(page)).toHaveCount(0);
  await page.getByRole("tab", { name: "Model" }).click();
  await expect(divider(page)).toBeVisible();
  // Another drawing has its own view.
  await typeCommand(page, "new");
  await expect(page.getByRole("tab", { name: /Drawing/ })).toHaveCount(2);
  await expect(divider(page)).toHaveCount(0);
  await page
    .getByRole("tab", { name: /Drawing/ })
    .first()
    .click();
  await expect(divider(page)).toBeVisible();
  await expect(commandLine(page)).toBeVisible();
  await still(page);
});

test.describe("in Spanish and light", () => {
  test("the names and the marks are there in every width", async ({ page }) => {
    await openWorkbench(page);
    await page.getByRole("button", { name: "Switch to light theme" }).click();
    await page.getByRole("button", { name: "Change language" }).click();
    await expect(page.getByRole("menuitem", { name: "Archivo" })).toBeVisible();
    await expect(page.locator(".bidcad-root").first()).toHaveAttribute("data-theme", "light");
    const line = page.locator("[data-bc-command-line]");
    for (const c of [
      "insunits 6",
      "gridmode 0",
      "wall 0,0 6,0 ",
      "wall 6,0 6,4 ",
      "wall 6,4 0,4 ",
      "zoom e",
    ]) {
      await line.fill(c);
      await line.press("Enter");
      if (c.startsWith("wall")) await page.keyboard.press("Escape");
    }
    await expect(canvasHost(page)).toHaveAttribute("data-entities", "3");
    await page.getByRole("button", { name: "Plano y 3D a la vez" }).first().click();
    await expect(page.getByRole("separator", { name: "Repartir el plano y la vista 3D" })).toBeVisible();
    await expect(page.getByTestId("loading")).toHaveCount(0);
    await keep(page, "light-es-first");
    await page
      .getByTestId("view3d-overlay")
      .getByRole("button", { name: /Entendido/ })
      .click();
    for (const [name, width, height] of [
      ["light-es-wide", 1440, 900],
      ["light-es-tablet", 820, 1180],
      ["light-es-phone", 390, 844],
      ["light-es-phone-on-its-side", 844, 390],
    ] as const) {
      await page.setViewportSize({ width, height });
      await expect(page.getByTestId("half-in-use")).toBeVisible();
      const size = await canvas(page).boundingBox();
      await expect
        .poll(async () => {
          const { plan, model } = await halves(page);
          return Math.round(Math.max(plan.width + model.width, plan.height + model.height)) + 6;
        })
        .toBeGreaterThanOrEqual(Math.floor(Math.max(size?.width ?? 0, size?.height ?? 0)) - 1);
      await still(page);
      await keep(page, name);
    }
  });
});
