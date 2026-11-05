// The production bundle must run under the strict Content-Security-Policy of an embedding host:
//   default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; worker-src 'self'; img-src 'self' data:
// support/csp-server.ts serves apps/web/dist with that header. No violation may be reported, either as a
// console error or as a `securitypolicyviolation` event.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { CSP } from "../support/csp.ts";
import { clickMenu } from "../support/qa1.ts";
import { DIALOG_LOADING_TIMEOUT_MS, waitForEngineReady } from "../support/workbench.ts";

const ORIGIN = `http://127.0.0.1:${process.env.BIDCAD_CSP_PORT ?? 47313}`;

test.use({ baseURL: ORIGIN });

/** Records every CSP violation the page reports, and every console error. */
async function watch(page: Page): Promise<{
  /** Violations of the current document; call before navigating away and keep what it returns. */
  violations: () => Promise<string[]>;
  problems: string[];
}> {
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    if (isConsoleError(message)) problems.push(message.text());
  });
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.defineProperty(window, "__cspViolations", { value: seen });
    document.addEventListener("securitypolicyviolation", (event) => {
      const where = event.sourceFile ? ` at ${event.sourceFile}:${event.lineNumber}` : "";
      const sample = event.sample ? ` [${event.sample.slice(0, 80)}]` : "";
      seen.push(`${event.violatedDirective} ${event.blockedURI}${where}${sample}`);
    });
  });
  const violations = () =>
    page.evaluate(() => (window as unknown as { __cspViolations: string[] }).__cspViolations.slice());
  return { violations, problems };
}

/** The fonts the engine registers on every start (engine-client's startup set, precached by the worker). */
const STARTUP_FONTS = [
  "LiberationSans-Regular.ttf",
  "LiberationSerif-Regular.ttf",
  "LiberationMono-Regular.ttf",
];

/**
 * Waits (bounded, never failing) until the page has finished reading the startup fonts. Leaving a page while
 * a font read the service worker answers is still streaming makes Firefox log the cancelled read as "A
 * ServiceWorker intercepted the request and encountered an unexpected error": the browser reporting the
 * abort, not a fault of the worker or of the policy.
 */
async function fontsSettled(page: Page): Promise<void> {
  await page
    .waitForFunction(
      (files) => {
        const done = performance
          .getEntriesByType("resource")
          .filter((e) => e instanceof PerformanceResourceTiming && e.responseEnd > 0)
          .map((e) => e.name);
        return files.every((f) => done.some((url) => url.endsWith(`/fonts/${f}`)));
      },
      STARTUP_FONTS,
      { timeout: 10_000 },
    )
    .catch(() => undefined);
}

test("serves the bundle with the strict policy", async ({ page }) => {
  const response = await page.goto("/");
  expect(response?.headers()["content-security-policy"]).toBe(CSP);
  await expect(page.getByRole("menubar", { name: "Main menu" })).toBeVisible();
});

test("the violation detector really detects an inline style (negative control)", async ({ page }) => {
  const { violations } = await watch(page);
  await page.goto("/");
  await page.evaluate(() => {
    const style = document.createElement("style");
    style.textContent = "body { outline: 1px solid red }";
    document.head.append(style);
  });
  await expect.poll(violations).not.toEqual([]);
});

test("runs the whole shell with no CSP violation", async ({ page }) => {
  const { violations, problems } = await watch(page);
  await page.goto("/");
  await expect(page).toHaveTitle("BidCad");
  const root = page.locator(".bidcad-root:not(.bidcad-portal)");
  await expect(root).toBeVisible();

  // The external stylesheet applied (style-src 'self'): tokens exist and the layout is the grid.
  expect(
    await root.evaluate((element) => getComputedStyle(element).getPropertyValue("--bc-text").trim()),
  ).not.toBe("");
  const canvasBox = await page.locator("canvas#bc-canvas").boundingBox();
  expect(canvasBox?.width).toBeGreaterThan(300);
  // The engine worker (worker-src 'self') runs its wasm ('wasm-unsafe-eval') and answers.
  await expect(page.getByTestId("canvas-host")).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });

  // Menus and tooltips (Radix portals, positioned through CSSOM).
  await page.getByRole("menuitem", { name: "File" }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Change language" }).hover();
  await expect(page.getByRole("tooltip")).toBeVisible();

  // Theme, lazy catalog chunk (same-origin dynamic import), persistence.
  const initial = await root.getAttribute("data-theme");
  const next = initial === "light" ? "dark" : "light";
  await page.getByRole("button", { name: `Switch to ${next} theme` }).click();
  await expect(root).toHaveAttribute("data-theme", next);
  await page.getByRole("button", { name: "Change language" }).click();
  await expect(page.getByRole("menuitem", { name: "Archivo" })).toBeVisible();
  // Back to English: the rest of the run (and the stored choice) is in the launch language.
  await page.getByRole("button", { name: "Cambiar idioma" }).click();
  await expect(page.getByRole("menuitem", { name: "File" })).toBeVisible();

  // Splitter resize writes inline sizes through CSSOM, not through style attributes in markup.
  const splitter = page.getByRole("separator", { name: "Resize tool sets" });
  await splitter.focus();
  await page.keyboard.press("ArrowRight");

  const reported = await violations();
  await fontsSettled(page);
  await page.reload();
  await expect(root).toHaveAttribute("data-theme", next);
  // Let the reloaded page finish starting its engine (and reading its fonts) before leaving it: navigating
  // away while the worker, the wasm or a font is still downloading makes WebKit log a cancelled load as an
  // "access control checks" console error and Firefox as a service worker "unexpected error", which is the
  // browser reporting the abort, not a policy problem.
  await expect(page.getByTestId("canvas-host")).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });
  await fontsSettled(page);

  reported.push(...(await violations()));
  await page.goto("/no-such-page");
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();

  reported.push(...(await violations()));
  expect(reported).toEqual([]);
  expect(problems).toEqual([]);
});

test("exports in the export worker with the service worker in the middle, and reloads cleanly", async ({
  page,
}) => {
  test.setTimeout(150_000);
  const { violations, problems } = await watch(page);
  await page.goto("/");
  const host = page.getByTestId("canvas-host");
  await expect(host).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });
  // The service worker installs, activates and takes the page over: from now on every font read (the
  // page's and the export worker's, which fetches the fonts again by URL) goes through it.
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null, null, { timeout: 90_000 });
  await fontsSettled(page);
  await page.getByRole("textbox", { name: "Command line" }).click();
  await page.keyboard.type("circle 0,0 5 ");
  await expect(host).toHaveAttribute("data-entities", "1", { timeout: 10_000 });

  await page.getByRole("menubar").getByRole("menuitem", { name: "File", exact: true }).click();
  await page.getByRole("menuitem", { name: /^Export(\.\.\.|…)/ }).click();
  const dialog = page.getByRole("dialog", { name: "Export" });
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  const [download] = await Promise.all([
    page.waitForEvent("download", { timeout: 90_000 }),
    dialog.getByRole("button", { name: "Export", exact: true }).click(),
  ]);
  expect(download.suggestedFilename()).not.toBe("");
  const reported = await violations();
  // Reload while the export worker is still alive (it closes after a quiet while).
  await page.reload();
  await expect(host).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });
  await fontsSettled(page);
  reported.push(...(await violations()));
  expect(reported).toEqual([]);
  expect(problems).toEqual([]);
});

/** One dialog per family of the dialog model, opened the way a person does (File, Format, Tools, ... menus). */
const DIALOGS: ReadonlyArray<{ family: string; path: readonly string[] }> = [
  { family: "settings (tabs, selects)", path: ["Tools", "Options..."] },
  { family: "drafting settings", path: ["Tools", "Drafting Settings..."] },
  { family: "units", path: ["Format", "Units..."] },
  { family: "layer manager (virtual grid)", path: ["Format", "Layers"] },
  { family: "linetype manager", path: ["Format", "Linetype..."] },
  { family: "text style (preview)", path: ["Format", "Text Style..."] },
  { family: "dimension style", path: ["Format", "Dimension Style..."] },
  { family: "colour (index grid, true colour)", path: ["Format", "Color..."] },
  { family: "lineweight", path: ["Format", "Lineweight..."] },
  { family: "hatch (pattern swatches)", path: ["Draw", "Hatch..."] },
  { family: "insert block", path: ["Insert", "Block..."] },
  { family: "quick select", path: ["Edit", "Quick Select..."] },
  { family: "find and replace", path: ["Edit", "Find..."] },
  { family: "keyboard shortcuts", path: ["Help", "Keyboard Shortcuts"] },
  { family: "command reference (virtual list)", path: ["Help", "Command Reference"] },
  { family: "about", path: ["Help", "About BidCad"] },
  { family: "plot (preview, selects)", path: ["File", "Print..."] },
  { family: "export (format tabs)", path: ["File", "Export..."] },
  { family: "insert table", path: ["Draw", "Table..."] },
  { family: "point style", path: ["Format", "Point Style..."] },
  { family: "page setup manager", path: ["File", "Page Setup Manager..."] },
  { family: "plot styles", path: ["Format", "Plot Style..."] },
  { family: "parameters manager (rows of fields)", path: ["Tools", "Parametric", "Parameters Manager"] },
  { family: "constraint settings (tabs, list)", path: ["Tools", "Parametric", "Constraint Settings"] },
  { family: "quickcalc (keypad, selects)", path: ["Tools", "Inquiry", "QuickCalc"] },
  { family: "external references", path: ["Window", "Reference Manager"] },
  { family: "view manager", path: ["View", "Named Views..."] },
  { family: "fonts manager (tabs, lists)", path: ["Format", "Fonts..."] },
  { family: "viewports (tiles)", path: ["View", "Viewports", "New Viewports..."] },
];

/** The violations reported since the last call, labelled with what the page was doing. */
function drain(violations: () => Promise<string[]>): (label: string) => Promise<string[]> {
  let taken = 0;
  return async (label) => {
    const all = await violations();
    const fresh = all.slice(taken).map((v) => `${label}: ${v}`);
    taken = all.length;
    return fresh;
  };
}

async function openDialog(page: Page, name?: string): Promise<Locator> {
  const dialog = name === undefined ? page.getByRole("dialog").first() : page.getByRole("dialog", { name });
  await expect(dialog).toBeVisible({ timeout: DIALOG_LOADING_TIMEOUT_MS });
  // The dialog is built again once the engine has answered with the drawing's values.
  await expect(page.getByText("Loading…")).toHaveCount(0, { timeout: DIALOG_LOADING_TIMEOUT_MS });
  return dialog;
}

test("every dialog family, a select, the colour picker, a tooltip and the tour run with no CSP violation", async ({
  page,
}) => {
  test.setTimeout(300_000);
  const { violations, problems } = await watch(page);
  const since = drain(violations);
  const reported: string[] = [];
  await page.goto("/");
  await waitForEngineReady(page);

  for (const { family, path } of DIALOGS) {
    await test.step(family, async () => {
      await clickMenu(page, path);
      const dialog = await openDialog(page);
      if (family.startsWith("settings")) {
        // A select's popup inside a modal dialog (positioned through the CSSOM).
        await dialog.getByRole("tab", { name: "User Preferences" }).click();
        await dialog.getByRole("combobox", { name: "Language" }).click();
        await expect(page.getByRole("option", { name: "English" })).toBeVisible();
        await page.keyboard.press("Escape");
      }
      if (family.startsWith("quickcalc")) {
        // The unit selects' popups inside a modal dialog.
        await dialog.getByRole("tab", { name: "Units" }).click();
        await dialog.getByRole("combobox", { name: "From" }).click();
        await expect(page.getByRole("option", { name: "mm", exact: true })).toBeVisible();
        await page.keyboard.press("Escape");
      }
      reported.push(...(await since(family)));
      await page.keyboard.press("Escape");
      await expect(page.getByRole("dialog")).toHaveCount(0);
    });
  }

  await test.step("colour picker popover on a layer swatch", async () => {
    const grid = page.getByRole("grid", { name: "Layers" });
    await expect(grid).toBeVisible();
    await grid.getByRole("button", { name: /^Color of 0: / }).click();
    const picker = page.getByRole("dialog", { name: "Color of 0" });
    await expect(picker).toBeVisible();
    await picker.getByRole("gridcell", { name: "Index 1, Red" }).click();
    await expect(picker).toBeHidden();
    reported.push(...(await since("colour picker")));
  });

  await test.step("context menu on the canvas", async () => {
    await page.locator("canvas#bc-canvas").click({ button: "right", position: { x: 300, y: 200 } });
    await expect(page.getByRole("menu")).toBeVisible();
    reported.push(...(await since("context menu")));
    // A press anywhere else closes it and goes no further.
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
  });

  await test.step("tooltip", async () => {
    await page.getByRole("button", { name: "Change language" }).hover();
    await expect(page.getByRole("tooltip")).toBeVisible();
    reported.push(...(await since("tooltip")));
  });

  await test.step("guided tour card and ring", async () => {
    await clickMenu(page, ["Help", "Getting Started"]);
    const dialog = page.getByRole("dialog", { name: "Getting Started" });
    await expect(dialog).toBeVisible();
    await dialog.getByRole("button", { name: "Start the tour" }).click();
    await expect(page.getByTestId("tour-card")).toBeVisible();
    await expect(page.getByTestId("tour-ring")).toBeVisible();
    reported.push(...(await since("tour")));
    await page.keyboard.press("Escape");
  });

  expect(reported).toEqual([]);
  expect(problems).toEqual([]);
});

test.describe("phone", () => {
  test.use({ viewport: { width: 360, height: 740 } });

  test("the drawers, the colour sheet and a dialog run with no CSP violation", async ({ page }) => {
    test.setTimeout(180_000);
    const { violations, problems } = await watch(page);
    const since = drain(violations);
    const reported: string[] = [];
    await page.goto("/");
    await waitForEngineReady(page);

    await page.getByRole("button", { name: "Menu", exact: true }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    reported.push(...(await since("menu drawer")));
    await page.getByRole("menuitem", { name: "Format", exact: true }).click();
    await page.getByRole("menuitem", { name: "Units..." }).click();
    // By name: the menu drawer is still leaving while the dialog opens, and it is a dialog too.
    const units = await openDialog(page, "Drawing Units");
    reported.push(...(await since("units dialog")));
    await page.keyboard.press("Escape");
    await expect(units).toBeHidden();

    await page.getByRole("button", { name: "Layers", exact: true }).click();
    const grid = page.getByRole("grid", { name: "Layers" });
    await expect(grid).toBeVisible();
    reported.push(...(await since("layers drawer")));
    await grid.getByRole("button", { name: /^Color of 0: / }).click();
    const picker = page.getByRole("dialog", { name: "Color of 0" });
    await expect(picker).toBeVisible();
    reported.push(...(await since("colour sheet")));

    expect(reported).toEqual([]);
    expect(problems).toEqual([]);
  });
});
