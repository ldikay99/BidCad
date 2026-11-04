// QA-2 regression specs, touch input (docs/qa/qa-2-responsive.md). Multi-touch is driven through the browser's
// touch events (CDP), so those specs run on Chromium only; single taps (Playwright's touchscreen) and the page
// policy also run on WebKit (Firefox has no mobile emulation). Each asserts the EXPECTED behaviour; the ones
// still open are tracked with `bug(...)` = test.fixme (QA2_RUN_FIXME=1 runs them for real).
import { expect, type Page, test } from "@playwright/test";
import { canvas, properties, screenPoint } from "../../support/canvas.ts";
import { bug, newTouch, openAt, rectOf, viewState } from "../../support/qa2.ts";
import { canvasHost, entities, history, typeCommand } from "../../support/workbench.ts";

const TABLET = { width: 1024, height: 768 };
/** Specs that put several fingers down at once, which only the Chromium protocol can emulate. */
const MULTI_TOUCH = /^QA2-01[1-4] /;

test.use({ hasTouch: true, isMobile: true });
test.beforeEach(({ browserName }, testInfo) => {
  test.skip(browserName === "firefox", "Firefox has no mobile (touch) emulation");
  test.skip(
    browserName !== "chromium" && MULTI_TOUCH.test(testInfo.title),
    "multi-touch input is emulated through the Chromium protocol",
  );
});

/** A 100-unit horizontal line, the view fitted to it. */
async function drawLine(page: Page): Promise<void> {
  await openAt(page, TABLET);
  await typeCommand(page, "line 0,0 100,0 ");
  await page.keyboard.press("Escape");
  await expect.poll(() => entities(page)).toBe(1);
  const overlays = page.getByTestId("canvas-overlays");
  const before = await overlays.getAttribute("data-view");
  await typeCommand(page, "zoom e");
  await expect(overlays).not.toHaveAttribute("data-view", before ?? "");
}

/** The line of `drawLine`, and the multi-touch handle. */
async function drawingWithLine(page: Page) {
  await drawLine(page);
  return newTouch(page);
}

async function canvasCentre(page: Page): Promise<{ x: number; y: number }> {
  const box = await rectOf(canvasHost(page));
  return { x: box.x + box.width / 2, y: box.y + box.height / 3 };
}

test("QA2-011 spreading two fingers on the canvas zooms in", async ({ page }) => {
  const touch = await drawingWithLine(page);
  const before = await viewState(page);
  const c = await canvasCentre(page);
  await touch.start([
    { x: c.x - 40, y: c.y },
    { x: c.x + 40, y: c.y },
  ]);
  for (let i = 1; i <= 8; i++) {
    await touch.move([
      { x: c.x - 40 - i * 15, y: c.y },
      { x: c.x + 40 + i * 15, y: c.y },
    ]);
  }
  await touch.end();
  // Zooming in means fewer world units per pixel.
  await expect.poll(async () => (await viewState(page)).pixelSize).toBeLessThan(before.pixelSize * 0.8);
  await touch.dispose();
});

test("QA2-011 pinching two fingers together on the canvas zooms out", async ({ page }) => {
  const touch = await drawingWithLine(page);
  const before = await viewState(page);
  const c = await canvasCentre(page);
  await touch.start([
    { x: c.x - 160, y: c.y },
    { x: c.x + 160, y: c.y },
  ]);
  for (let i = 1; i <= 8; i++) {
    await touch.move([
      { x: c.x - 160 + i * 15, y: c.y },
      { x: c.x + 160 - i * 15, y: c.y },
    ]);
  }
  await touch.end();
  await expect.poll(async () => (await viewState(page)).pixelSize).toBeGreaterThan(before.pixelSize * 1.25);
  await touch.dispose();
});

test("QA2-012 dragging two fingers on the canvas pans the drawing", async ({ page }) => {
  const touch = await drawingWithLine(page);
  const before = await viewState(page);
  const c = await canvasCentre(page);
  await touch.start([
    { x: c.x - 40, y: c.y },
    { x: c.x + 40, y: c.y },
  ]);
  for (let i = 1; i <= 8; i++) {
    await touch.move([
      { x: c.x - 40 + i * 10, y: c.y },
      { x: c.x + 40 + i * 10, y: c.y },
    ]);
  }
  await touch.end();
  // The drawing follows the fingers to the right, so the view centre moves left in world coordinates.
  await expect.poll(async () => (await viewState(page)).cx).toBeLessThan(before.cx - 40 * before.pixelSize);
  await touch.dispose();
});

test("QA2-013 pressing and holding a finger on the canvas opens the shortcut menu", async ({ page }) => {
  const touch = await drawingWithLine(page);
  const c = await canvasCentre(page);
  await touch.start([c]);
  await expect(page.getByRole("menu")).toBeVisible({ timeout: 4_000 });
  await touch.end();
  await touch.dispose();
});

test("QA2-014 a second finger touching the canvas during LINE does not place a point", async ({ page }) => {
  await openAt(page, TABLET);
  await typeCommand(page, "line 0,0");
  await expect(history(page)).toContainText("Specify first point: 0,0");
  const touch = await newTouch(page);
  const c = await canvasCentre(page);
  await touch.start([
    { x: c.x - 40, y: c.y },
    { x: c.x + 40, y: c.y },
  ]);
  await touch.move([
    { x: c.x - 60, y: c.y },
    { x: c.x + 60, y: c.y },
  ]);
  await touch.end();
  // A marker command after the gesture: input is handled in order, so by the time the point exists, any
  // segment the gesture made is in the count too.
  await page.keyboard.press("Escape");
  await typeCommand(page, "point 50,50");
  await expect.poll(() => entities(page)).toBeGreaterThanOrEqual(1);
  expect(await entities(page), "the gesture must not have drawn line segments").toBe(1);
  await touch.dispose();
});

test("QA2-017 tapping 12 px away from a line selects it (finger-sized pick radius)", async ({ page }) => {
  await drawLine(page);
  const p = await screenPoint(page, 50, 0);
  await page.touchscreen.tap(p.x, p.y - 12);
  await expect(properties(page)).toContainText("1 object selected");
});

test("QA2-017 tapping 12 px away from a grip of the selected line starts the stretch", async ({ page }) => {
  await drawLine(page);
  const middle = await screenPoint(page, 50, 0);
  await page.touchscreen.tap(middle.x, middle.y);
  await expect(properties(page)).toContainText("1 object selected");
  const end = await screenPoint(page, 100, 0);
  await page.touchscreen.tap(end.x - 9, end.y - 9);
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("STRETCH");
});

bug("QA2-015 on a touch screen the main controls are at least 44 x 44 px", async ({ page }) => {
  await openAt(page, { width: 1366, height: 768 });
  const small = await page.evaluate(() => {
    const selector = [
      '[role="menubar"] [role="menuitem"]',
      '[role="toolbar"] button',
      '[role="tablist"] [role="tab"]',
      "aside button",
      "footer button",
    ].join(", ");
    const out: string[] = [];
    for (const el of document.querySelectorAll(selector)) {
      const b = el.getBoundingClientRect();
      if (b.width < 2 || b.height < 2) continue;
      if (b.width < 44 || b.height < 44) {
        const name = (el.getAttribute("aria-label") ?? el.textContent ?? "").trim().slice(0, 24);
        out.push(`${name} ${Math.round(b.width)}x${Math.round(b.height)}`);
      }
    }
    return out;
  });
  expect(small, "main controls smaller than 44x44 on a touch screen").toEqual([]);
});

bug("QA2-016 on a touch screen no control or splitter is smaller than 24 px", async ({ page }) => {
  await openAt(page, { width: 1366, height: 768 });
  const tiny = await page.evaluate(() => {
    const selector =
      'button, [role="menuitem"], [role="tab"], [role="switch"], [role="checkbox"], [role="separator"], input:not([type="file"])';
    const out: string[] = [];
    for (const el of document.querySelectorAll(selector)) {
      const style = getComputedStyle(el);
      if (style.visibility === "hidden" || style.display === "none") continue;
      const b = el.getBoundingClientRect();
      if (b.width < 2 && b.height < 2) continue;
      if (b.width < 24 || b.height < 24) {
        const name = (el.getAttribute("aria-label") ?? el.textContent ?? el.tagName).trim().slice(0, 24);
        out.push(`${name} ${Math.round(b.width)}x${Math.round(b.height)}`);
      }
    }
    return out;
  });
  expect(tiny, "controls smaller than 24x24 on a touch screen").toEqual([]);
});

test("QA2-021 the page opts out of pull-to-refresh and double-tap zoom so the workbench owns its gestures", async ({
  page,
}) => {
  await openAt(page, TABLET);
  const policy = await page.evaluate(() => {
    const root = document.querySelector("header")?.parentElement;
    return {
      overscroll: getComputedStyle(document.documentElement).overscrollBehaviorY,
      touchAction: root ? getComputedStyle(root).touchAction : "missing",
    };
  });
  expect(policy.overscroll).toBe("none");
  expect(policy.touchAction).toMatch(/manipulation|none|pan/);
  await expect(canvas(page)).toHaveCSS("touch-action", "none");
});
