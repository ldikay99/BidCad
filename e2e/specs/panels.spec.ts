// Panels that close and come back, on the two laptop sizes: how much of the window the drawing gets
// before and after, that the drawing keeps its centre and scale, and how much of the 3D view a palette
// leaves free. BIDCAD_PANELS_SHOTS=<folder> keeps pictures to look at.
import { expect as base, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { canvasHost, openWorkbench, typeCommand } from "../support/workbench.ts";

/** Without a graphics processor a frame of the 3D view takes seconds on a busy machine. */
const expect = base.configure({ timeout: 30_000 });

const SHOTS = process.env.BIDCAD_PANELS_SHOTS;
const SIZES = [
  { width: 1366, height: 768 },
  { width: 1280, height: 720 },
];

/** The part of the window the drawing gets. */
async function share(page: Page): Promise<number> {
  const box = await canvasHost(page).boundingBox();
  const size = page.viewportSize();
  if (box === null || size === null) throw new Error("the canvas is not visible");
  return (box.width * box.height) / (size.width * size.height);
}

/** The engine's view of the plan: centre and drawing units per pixel. */
async function view(page: Page): Promise<number[]> {
  const value = await page.getByTestId("canvas-overlays").getAttribute("data-view");
  return (value ?? "").split(",").slice(0, 3).map(Number);
}

async function expectSameView(page: Page, before: number[]): Promise<void> {
  await expect
    .poll(async () =>
      (await view(page)).every((n, i) => Math.abs(n - (before[i] ?? 0)) < 1e-6 * Math.max(1, n)),
    )
    .toBe(true);
}

async function keep(page: Page, name: string): Promise<void> {
  if (SHOTS !== undefined) await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });

for (const size of SIZES) {
  const at = `${size.width}x${size.height}`;

  test.describe(`panels at ${at}`, () => {
    test.use({ viewport: size });
    test.skip(({ browserName }) => browserName !== "chromium", "layout measurements: chromium only");

    const errors: string[] = [];
    test.beforeEach(({ page }) => {
      test.setTimeout(240_000);
      errors.length = 0;
      page.on("console", (m) => {
        if (isConsoleError(m)) errors.push(m.text());
      });
      page.on("pageerror", (e) => errors.push(e.message));
    });
    test.afterEach(() => {
      expect(errors).toEqual([]);
    });

    test("each region gives its room to the drawing and takes it back", async ({ page }) => {
      await openWorkbench(page);
      await typeCommand(page, "line 0,0 100,60 ");
      await page.keyboard.press("Escape");
      await typeCommand(page, "zoom e");
      await expect(page.getByTestId("canvas-overlays")).toHaveAttribute("data-view", /,/);
      const start = await share(page);
      const looked = await view(page);
      await keep(page, `plan-${at}-open`);

      await button(page, "Close the tools").click();
      await expect(button(page, "Open Tools")).toBeFocused();
      await button(page, "Close the palettes").click();
      await expect(button(page, "Open Layers")).toBeFocused();
      await button(page, "Shrink to one line").click();
      await expect.poll(() => share(page)).toBeGreaterThan(start + 0.2);
      const closed = await share(page);
      await expectSameView(page, looked);
      await keep(page, `plan-${at}-closed`);

      await button(page, "Only the drawing").click();
      await expect.poll(() => share(page)).toBeGreaterThan(0.97);
      await expectSameView(page, looked);
      await keep(page, `plan-${at}-only`);
      process.stdout.write(
        `${at}: drawing ${Math.round(start * 100)} % -> ${Math.round(closed * 100)} % closed, ${Math.round((await share(page)) * 100)} % only\n`,
      );

      await page.keyboard.press("Escape");
      await expect.poll(() => share(page)).toBeCloseTo(closed, 3);

      // Remembered by the next visit; everything opens from the menu.
      await page.reload();
      await openWorkbench(page);
      await expect(button(page, "Open Tools")).toBeVisible();
      // The line is unsaved work: the banner that offers it takes a row of its own.
      await button(page, "Discard").click();
      await page.getByRole("menuitem", { name: "View", exact: true }).click();
      await page.getByRole("menuitem", { name: "Panels" }).click();
      await page.getByRole("menuitem", { name: "Show All Panels" }).click();
      await expect.poll(() => share(page)).toBeCloseTo(start, 3);
    });

    test("the palettes over the 3D view leave most of it free", async ({ page }) => {
      await openWorkbench(page);
      await typeCommand(page, "insunits 6");
      for (const w of ["0,0 6,0", "6,0 6,4", "6,4 0,4", "0,4 0,0"]) {
        await typeCommand(page, `wall ${w} `);
        await page.keyboard.press("Escape");
      }
      await typeCommand(page, "zoom e");
      await page
        .getByRole("group", { name: "View mode" })
        .first()
        .getByRole("button", { name: "3D view" })
        .click();
      await expect(page.getByTestId("view-cube")).toBeVisible();
      await expect(page.getByTestId("loading")).toHaveCount(0);
      const hints = page.getByRole("region", { name: "How to move in 3D" });
      if (await hints.isVisible()) await hints.getByRole("button", { name: "Got it" }).click();
      await keep(page, `3d-${at}-open`);

      const free = async (name: string): Promise<number> => {
        const palette = await page.getByRole("dialog", { name }).boundingBox();
        const drawing = await canvasHost(page).boundingBox();
        if (palette === null || drawing === null) throw new Error("the palette is not visible");
        return 1 - palette.width / drawing.width;
      };
      const tools = page.getByRole("toolbar", { name: "3D view tools" });
      await tools.getByRole("button", { name: "Render a picture" }).click();
      await expect.poll(() => free("Render")).toBeGreaterThanOrEqual(0.6);
      const share3d = await free("Render");
      process.stdout.write(
        `${at}: the render palette leaves ${Math.round(share3d * 100)} % of the 3D view free\n`,
      );
      await keep(page, `3d-${at}-render`);
      await button(page, "Shrink to the title").click();
      await keep(page, `3d-${at}-render-shrunk`);
      await page.getByRole("dialog", { name: "Render" }).getByRole("button", { name: "Close" }).click();

      await button(page, "Only the drawing").click();
      await expect(page.getByTestId("view-cube")).toBeHidden();
      await expect(tools).toBeHidden();
      await keep(page, `3d-${at}-only`);
      await button(page, "Only the drawing").click();
      await expect(page.getByTestId("view-cube")).toBeVisible();
    });
  });
}
