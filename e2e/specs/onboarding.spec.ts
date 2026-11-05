// Onboarding against the real engine in the production bundle, at a desktop and a phone size: the sample
// drawings on the Start page (nothing is fetched until one is opened), the guided tour "Your first drawing"
// run end to end with real actions (each step finishes from the engine's state), the first-run offer, the
// command hints, and Esc.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { canvas, clickAt } from "../support/canvas.ts";
import { insideViewport, openAt, rectOf, type Size, viewportOf } from "../support/qa2.ts";
import {
  canvasHost,
  commandLine,
  ENGINE_READY_TIMEOUT_MS,
  typeCommand,
  waitForEngineReady,
} from "../support/workbench.ts";

// Every test starts the engine (some twice, with a reload): a slow machine needs more than the 60 s default.
test.describe.configure({ timeout: 150_000 });

interface Layout extends Size {
  readonly name: string;
  readonly phone: boolean;
}

const LAYOUTS: readonly Layout[] = [
  { name: "desktop 1440x900", width: 1440, height: 900, phone: false },
  { name: "phone 360x740", width: 360, height: 740, phone: true },
];

const SAMPLES = [
  { id: "residential-building", name: "Residential building", title: "Residential building.dxf" },
  { id: "mechanical-assembly", name: "Mechanical assembly", title: "Mechanical assembly.dxf" },
  { id: "subdivision-site-plan", name: "Subdivision site plan", title: "Subdivision site plan.dxf" },
] as const;

const startPage = (page: Page): Locator => page.getByTestId("start-page");
const card = (page: Page): Locator => page.getByTestId("tour-card");
const cardTitle = (page: Page): Locator => card(page).getByRole("heading");

/** A driven browser reports `navigator.webdriver`, which keeps first-run behaviour off; this plays a person. */
async function playAPerson(page: Page, options: { visited?: boolean } = {}): Promise<void> {
  await page.addInitScript((visited) => {
    Object.defineProperty(navigator, "webdriver", { get: () => false });
    // A later visit remembers the earlier one (the key `bidcad:visited`).
    if (visited && localStorage.getItem("bidcad:visited") === null)
      localStorage.setItem("bidcad:visited", "1");
  }, options.visited === true);
}

/** The first drawing's tab (a name on the "Drawings" dropdown on narrow screens). */
const drawingTab = (page: Page): Locator =>
  page
    .getByRole("tab", { name: /^Drawing\d+$/ })
    .or(page.getByRole("button", { name: /^Drawings$/ }).filter({ hasText: /\d/ }));

/** Opens the app for a person who has never been here: the engine is ready and the Start page is showing. */
async function openFirstVisit(page: Page, size: Size): Promise<void> {
  await page.setViewportSize({ width: size.width, height: size.height });
  await page.goto("/");
  await waitForEngineReady(page);
  await expect(startPage(page)).toBeVisible({ timeout: ENGINE_READY_TIMEOUT_MS });
}

/** Closes every drawing: the Start page shows. */
async function showStartPage(page: Page): Promise<void> {
  await typeCommand(page, "closeall");
  // Closing a drawing of thousands of entities takes a moment on the unoptimised development engine.
  await expect(startPage(page)).toBeVisible({ timeout: 60_000 });
}

/** Share of the canvas that is not the background colour: the drawing is on screen. */
async function inkOnCanvas(page: Page): Promise<number> {
  const png = await canvas(page).screenshot();
  return page.evaluate(async (base64) => {
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    const scratch = new OffscreenCanvas(bitmap.width, bitmap.height);
    const context = scratch.getContext("2d");
    if (context === null) return -1;
    context.drawImage(bitmap, 0, 0);
    const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height);
    const [r0, g0, b0] = [data[0] ?? 0, data[1] ?? 0, data[2] ?? 0];
    let ink = 0;
    for (let i = 0; i < data.length; i += 4) {
      const d =
        Math.abs((data[i] ?? 0) - r0) + Math.abs((data[i + 1] ?? 0) - g0) + Math.abs((data[i + 2] ?? 0) - b0);
      if (d > 60) ink += 1;
    }
    return ink / (data.length / 4);
  }, png.toString("base64"));
}

/** The tour card and its ring stay inside the visible viewport. */
async function expectCardOnScreen(page: Page): Promise<void> {
  await expect(card(page)).toBeVisible();
  await expect
    .poll(
      async () => {
        const box = await rectOf(card(page));
        return insideViewport(box, viewportOf(page)) ? "inside" : JSON.stringify(box);
      },
      { message: "tour card on screen" },
    )
    .toBe("inside");
}

/** Opens Help > Getting Started (the menu bar, or the Menu drawer on a phone). */
async function openGettingStarted(page: Page, phone: boolean): Promise<Locator> {
  if (phone) {
    await page.getByRole("button", { name: "Menu", exact: true }).click();
    await page.getByRole("menuitem", { name: "Help", exact: true }).click();
  } else {
    await page.getByRole("menubar").getByRole("menuitem", { name: "Help", exact: true }).click();
  }
  await page.getByRole("menuitem", { name: "Getting Started", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Getting Started" });
  await expect(dialog).toBeVisible();
  return dialog;
}

for (const layout of LAYOUTS) {
  test.describe(layout.name, () => {
    test("the samples open from the Start page and render; nothing is fetched before", async ({ page }) => {
      // Three drawings, one of them with thousands of entities, on the unoptimised development engine.
      test.setTimeout(240_000);
      const requests: string[] = [];
      page.on("request", (request) => requests.push(new URL(request.url()).pathname));
      await openAt(page, layout);
      await showStartPage(page);
      const cards = page.getByTestId("sample-cards");
      await expect(cards).toBeVisible();
      for (const sample of SAMPLES)
        await expect(cards.getByRole("button", { name: sample.name })).toBeVisible();
      // Only the small previews were requested, never a drawing.
      await expect.poll(() => requests.filter((p) => p.endsWith(".webp")).length).toBeGreaterThan(0);
      expect(requests.filter((p) => p.endsWith(".dxf"))).toEqual([]);
      // The page does not scroll sideways.
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      expect(overflow).toBeLessThanOrEqual(0);

      for (const sample of SAMPLES) {
        const button = page.getByTestId("sample-cards").getByRole("button", { name: sample.name });
        await button.scrollIntoViewIfNeeded();
        await button.click();
        await expect(startPage(page)).toBeHidden({ timeout: 60_000 });
        await expect(canvasHost(page)).toHaveAttribute("data-entities", /^[1-9]\d{2,}$/, { timeout: 60_000 });
        await expect.poll(() => requests.filter((p) => p.endsWith(`${sample.id}.dxf`)).length).toBe(1);
        await expect.poll(() => inkOnCanvas(page), { timeout: 30_000 }).toBeGreaterThan(0.002);
        await showStartPage(page);
      }
    });

    test("the tour runs end to end from real actions", async ({ page }) => {
      test.setTimeout(180_000);
      await openAt(page, layout);
      // A known view, so the clicks below land on known drawing points.
      await typeCommand(page, "zoom w -5,-5 25,25");

      // Start it the way a person would: Help > Getting Started (desktop), the Start page (phone).
      if (layout.phone) {
        await showStartPage(page);
        await startPage(page).getByRole("button", { name: "Take the tour" }).click();
      } else {
        const dialog = await openGettingStarted(page, false);
        await dialog.getByRole("button", { name: "Start the tour" }).click();
      }
      await expectCardOnScreen(page);
      if (layout.phone) await typeCommand(page, "zoom w -5,-5 25,25");

      // 1. A line with the mouse.
      await expect(cardTitle(page)).toHaveText("Draw a line");
      await expect(card(page).getByText("Your first drawing, step 1 of 7")).toBeVisible();
      await expect(page.getByTestId("tour-ring")).toBeVisible();
      await typeCommand(page, "l");
      await clickAt(page, 2, 2);
      await clickAt(page, 12, 8);
      await page.keyboard.press("Enter");

      // 2. A line by typing coordinates.
      await expect(cardTitle(page)).toHaveText("Draw by typing coordinates", { timeout: 15_000 });
      await expectCardOnScreen(page);
      await typeCommand(page, "l");
      await typeCommand(page, "5,15");
      await typeCommand(page, "20,15");
      await page.keyboard.press("Enter");

      // 3. Object snap: a line that starts at the end of another.
      await expect(cardTitle(page)).toHaveText("Snap to an object", { timeout: 15_000 });
      await expectCardOnScreen(page);
      await typeCommand(page, "l");
      await clickAt(page, 12, 8);
      await clickAt(page, 20, 3);
      await page.keyboard.press("Enter");

      // 4. A colour from the colour picker (Properties).
      await expect(cardTitle(page)).toHaveText("Change a colour", { timeout: 15_000 });
      await expectCardOnScreen(page);
      if (layout.phone) await page.getByRole("button", { name: "Properties", exact: true }).click();
      await page
        .getByRole("region", { name: "Properties" })
        .getByRole("button", { name: /^Color/ })
        .click();
      await page.getByRole("gridcell", { name: "Index 1, Red" }).click();

      // 5. A layer.
      await expect(cardTitle(page)).toHaveText("Add a layer", { timeout: 15_000 });
      await expectCardOnScreen(page);
      if (layout.phone) {
        // The properties drawer covers the bar: close it, then open Layers.
        await page.keyboard.press("Escape");
        await page.getByRole("button", { name: "Layers", exact: true }).click();
      }
      await page.getByRole("button", { name: "New layer" }).click();
      await expect(page.getByRole("textbox", { name: "Layer name" })).toBeFocused();
      await page.keyboard.type("Walls");
      await page.keyboard.press("Enter");

      // 6. Undo.
      await expect(cardTitle(page)).toHaveText("Undo a change", { timeout: 15_000 });
      if (layout.phone) await page.keyboard.press("Escape");
      await expectCardOnScreen(page);
      await page.getByRole("button", { name: "Undo", exact: true }).click();

      // 7. Save: the Save As dialog opens; the tour ends once it is closed.
      await expect(cardTitle(page)).toHaveText("Save your drawing", { timeout: 15_000 });
      await expectCardOnScreen(page);
      if (layout.phone) {
        await page.getByRole("button", { name: "Menu", exact: true }).click();
        await page.getByRole("menuitem", { name: "File", exact: true }).click();
        await page.getByRole("menuitem", { name: "Save", exact: true }).click();
      } else {
        await page.getByRole("button", { name: "Save", exact: true }).click();
      }
      const saveAs = page.getByRole("dialog", { name: "Save Drawing As" });
      await expect(saveAs).toBeVisible();
      await saveAs.getByRole("button", { name: "Cancel" }).click();
      const finish = page.getByTestId("tour-finish");
      await expect(finish).toBeVisible({ timeout: 15_000 });
      await expect(finish.getByRole("heading")).toHaveText("You are ready");
      await finish.getByRole("button", { name: "Done" }).click();
      await expect(finish).toBeHidden();
    });

    test("Esc closes the tour and Getting Started resumes it where it stopped", async ({ page }) => {
      await openAt(page, layout);
      const dialog = await openGettingStarted(page, layout.phone);
      await dialog.getByRole("button", { name: "Start the tour" }).click();
      await expectCardOnScreen(page);
      await card(page).getByRole("button", { name: "Skip step" }).click();
      await expect(cardTitle(page)).toHaveText("Draw by typing coordinates");
      // The tour never blocks the canvas: the page underneath still takes input.
      await commandLine(page).click();
      await page.keyboard.press("Escape");
      await expect(card(page)).toBeHidden();

      const again = await openGettingStarted(page, layout.phone);
      await again.getByRole("button", { name: "Continue the tour (step 2 of 7)" }).click();
      await expect(cardTitle(page)).toHaveText("Draw by typing coordinates");
      await expect(card(page).getByRole("button", { name: "Close tour" })).toBeVisible();
    });

    test("the first visit of a person starts on the Start page; later visits open a drawing", async ({
      page,
    }) => {
      await playAPerson(page);
      await openFirstVisit(page, layout);
      // New, Open, the tour and the samples; no Drawing1 that nobody asked for.
      for (const name of ["New Drawing (Metric)", "New Drawing (Imperial)", "Open…", "Take the tour"])
        await expect(startPage(page).getByRole("button", { name })).toBeVisible();
      await expect(startPage(page).getByTestId("sample-cards")).toBeVisible();
      await expect(drawingTab(page)).toHaveCount(0);
      // The Start page carries the tour's button, so no "New to BidCad?" card on top of it.
      await page.waitForTimeout(1_000);
      await expect(page.getByTestId("tour-offer")).toHaveCount(0);
      // Starting a drawing is one click.
      await startPage(page).getByRole("button", { name: "New Drawing (Metric)" }).click();
      await expect(startPage(page)).toBeHidden({ timeout: 30_000 });
      await expect(drawingTab(page)).toBeVisible();
      // The next visit is a later visit: today's behaviour, a drawing to work in.
      await page.reload();
      await waitForEngineReady(page);
      await expect(drawingTab(page)).toBeVisible({ timeout: ENGINE_READY_TIMEOUT_MS });
      await page.waitForTimeout(1_000);
      await expect(startPage(page)).toHaveCount(0);
    });

    test("the first-run offer appears once, to a person", async ({ page }) => {
      // A later visit: the first one starts on the Start page, which has the tour's button itself.
      await playAPerson(page, { visited: true });
      await openAt(page, layout);
      const offer = page.getByTestId("tour-offer");
      await expect(offer).toBeVisible();
      await expect
        .poll(async () => insideViewport(await rectOf(offer), viewportOf(page)), {
          message: "offer on screen",
        })
        .toBe(true);
      await offer.getByRole("button", { name: "Not now" }).click();
      await expect(offer).toBeHidden();
      await page.reload();
      await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready", { timeout: 45_000 });
      await expect(page.getByRole("button", { name: /^Undo$/ })).toBeVisible({ timeout: 45_000 });
      // Give a late offer the time it would need, then check it did not come.
      await page.waitForTimeout(1_500);
      await expect(page.getByTestId("tour-offer")).toHaveCount(0);
    });

    test("command hints show on a desktop command line, can be dismissed, and never show on a phone", async ({
      page,
    }) => {
      await openAt(page, layout);
      const hint = page.getByTestId("command-hint");
      if (layout.phone) {
        await page.waitForTimeout(500);
        await expect(hint).toHaveCount(0);
        return;
      }
      await expect(hint).toBeVisible();
      await expect(hint.getByRole("note")).toHaveText(/^(Type|Press) /);
      // Typing takes the hint away; the box is empty again and it comes back.
      await commandLine(page).click();
      await page.keyboard.type("l");
      await expect(hint).toHaveCount(0);
      await page.keyboard.press("Escape");
      await expect(hint).toBeVisible();
      // It does not sit over what the person types.
      const row = await rectOf(commandLine(page));
      const box = await rectOf(hint);
      expect(box.x).toBeGreaterThanOrEqual(row.x - 1);
      await hint.getByRole("button", { name: "Hide command hints" }).click();
      await expect(hint).toHaveCount(0);
      await page.reload();
      await expect(page.getByRole("button", { name: /^Undo$/ })).toBeVisible({ timeout: 45_000 });
      await page.waitForTimeout(500);
      await expect(page.getByTestId("command-hint")).toHaveCount(0);
    });
  });
}

test("the hints name real commands: every alias they mention exists", async ({ page }) => {
  await openAt(page, LAYOUTS[0] as Layout);
  // Each alias is accepted at the command line (the engine would answer an unknown one with an error).
  for (const alias of ["l", "c", "m", "tr", "o", "u", "z"]) {
    await typeCommand(page, alias);
    await expect(page.getByRole("log", { name: /Command history/ })).not.toContainText(/Unknown command/i);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
  }
});
