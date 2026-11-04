// The production bundle connected to the engine worker: it loads the worker and the wasm (no 404s),
// draws what is typed at the command line, undoes with Ctrl+Z, opens a DXF through the file input,
// saves it back as a download and re-opens it, toggles ORTHO with F8, and shows the engine's startup status
// (the phase while it starts, Retry when it could not).
import { readFile } from "node:fs/promises";
import { expect, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import {
  canvasHost,
  commandLine,
  ENGINE_READY_TIMEOUT_MS,
  entities,
  history,
  openWorkbench,
  revision,
  SAMPLE_DXF,
  typeCommand,
  waitForEngineReady,
} from "../support/workbench.ts";

test("the production build loads the engine worker and its wasm", async ({ page }) => {
  const problems: string[] = [];
  const failed: string[] = [];
  const loaded: string[] = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => {
    if (isConsoleError(m)) problems.push(m.text());
  });
  page.on("response", (r) => {
    if (r.status() >= 400) failed.push(`${r.status()} ${r.url()}`);
    else loaded.push(r.url());
  });
  page.on("requestfailed", (r) => failed.push(`failed ${r.url()}`));
  await openWorkbench(page);
  expect(failed).toEqual([]);
  expect(loaded.some((u) => /\/assets\/worker-[\w-]+\.js$/.test(u))).toBe(true);
  expect(loaded.some((u) => /\/assets\/bidcad_wasm_bg-[\w-]+\.wasm$/.test(u))).toBe(true);
  await expect(page.getByRole("button", { name: "ORTHO" })).toBeEnabled();
  expect(problems).toEqual([]);
});

test("draws a closed line typed at the command line", async ({ page }) => {
  await openWorkbench(page);
  const before = await revision(page);
  await typeCommand(page, "line 0,0 10,0 10,10 c");
  await expect.poll(() => entities(page)).toBe(3);
  expect(await revision(page)).toBeGreaterThan(before);
  const log = history(page);
  await expect(log).toContainText("Command: LINE");
  await expect(log).toContainText("Specify first point: 0,0");
  await expect(log).toContainText("Specify next point or [Undo]: 10,0");
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("Command:");
});

test("draws a circle and undoes it with Ctrl+Z", async ({ page }) => {
  await openWorkbench(page);
  await commandLine(page).click();
  await page.keyboard.type("circle 0,0 5 ");
  await expect.poll(() => entities(page)).toBe(1);
  await page.keyboard.press("Control+z");
  await expect.poll(() => entities(page)).toBe(0);
});

test("clicks a keyword in the prompt and cancels with Esc on the canvas", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "circle");
  const diameter = page.getByRole("button", { name: "3P" });
  await expect(diameter).toBeVisible();
  await diameter.click();
  await expect(history(page)).toContainText("3P");
  await page.locator("canvas#bc-canvas").focus();
  await page.keyboard.press("Escape");
  await expect(history(page)).toContainText("*Cancel*");
  await expect(page.getByRole("log", { name: "Command prompt" })).toContainText("Command:");
});

test("opens a DXF with the file input, saves it as a download and re-opens it", async ({ page }) => {
  // The save picker would open a native dialog: use the download path every browser has.
  await page.addInitScript(() => {
    delete (window as { showSaveFilePicker?: unknown }).showSaveFilePicker;
  });
  await openWorkbench(page);
  await page.getByTestId("file-input").setInputFiles({
    name: "sample.dxf",
    mimeType: "application/dxf",
    buffer: Buffer.from(SAMPLE_DXF),
  });
  await expect(page.getByRole("tab", { name: "sample.dxf" })).toBeVisible();
  await expect.poll(() => entities(page)).toBe(2);

  await typeCommand(page, "circle 0,0 3");
  await expect.poll(() => entities(page)).toBe(3);
  await expect(page.getByRole("img", { name: "Unsaved changes" })).toBeVisible();

  await page.getByRole("menuitem", { name: "File" }).click();
  await page.getByRole("menuitem", { name: /^Save As…/ }).click();
  const dialog = page.getByRole("dialog", { name: "Save Drawing As" });
  await dialog.getByRole("textbox", { name: "File name" }).fill("roundtrip.dxf");
  await dialog.getByRole("combobox", { name: "DXF version" }).click();
  await page.getByRole("option", { name: "R2018" }).click();
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    dialog.getByRole("button", { name: "Save" }).click(),
  ]);
  expect(download.suggestedFilename()).toBe("roundtrip.dxf");
  const path = await download.path();
  const saved = await readFile(path);
  expect(saved.toString("latin1")).toContain("ENTITIES");
  await expect(page.getByRole("img", { name: "Unsaved changes" })).toBeHidden();

  await page.getByTestId("file-input").setInputFiles({
    name: "roundtrip.dxf",
    mimeType: "application/dxf",
    buffer: saved,
  });
  // The saved drawing took the new name, and the re-opened copy is a second tab with the same name.
  await expect(page.getByRole("tab", { name: "roundtrip.dxf" })).toHaveCount(2);
  await expect.poll(() => entities(page)).toBe(3);
  await download.delete();
});

test("shows that DWG needs the server", async ({ page }) => {
  await openWorkbench(page);
  await page.getByTestId("file-input").setInputFiles({
    name: "plan.dwg",
    mimeType: "application/octet-stream",
    buffer: Buffer.from("AC1032"),
  });
  await expect(page.getByText(/Opening DWG files requires the server/)).toBeVisible();
});

test("toggles ORTHO with F8", async ({ page }) => {
  await openWorkbench(page);
  const ortho = page.getByRole("button", { name: "ORTHO" });
  await expect(ortho).toBeEnabled();
  await expect(ortho).toHaveAttribute("aria-pressed", "false");
  await page.locator("canvas#bc-canvas").focus();
  await page.keyboard.press("F8");
  await expect(ortho).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("F8");
  await expect(ortho).toHaveAttribute("aria-pressed", "false");
  await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready");
});

// Startup status: the canvas never sits blank while the engine starts, and a start that fails offers Retry.
// The engine's wasm request is held or refused through `page.route`; service workers are blocked so the
// request reaches the network (and the route) on every attempt.
test.describe("engine startup status", () => {
  test.use({ serviceWorkers: "block" });
  const WASM = /\/assets\/bidcad_wasm_bg-[\w-]+\.wasm$/;

  test("names the startup phase while the engine is compiled, and records the startup marks", async ({
    page,
  }) => {
    let release: () => void = () => undefined;
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route(WASM, async (route) => {
      await held;
      await route.continue();
    });
    await page.goto("/");
    const status = page.getByTestId("engine-status");
    await expect(status).toContainText("Starting the drawing engine…");
    await expect(status).toContainText("Step 2 of 4: Preparing the engine");
    await expect(canvasHost(page)).toHaveAttribute("data-engine", "starting");
    await expect(canvasHost(page)).toHaveAttribute("data-engine-phase", "wasm");
    release();
    await waitForEngineReady(page);
    await expect(status).toHaveCount(0);
    const marks = await page.evaluate(() =>
      performance
        .getEntriesByType("mark")
        .map((m) => m.name)
        .filter((n) => n.startsWith("bidcad-engine:")),
    );
    expect(marks).toEqual(
      ["worker", "wasm", "engine", "journal", "ready"].map((phase) => `bidcad-engine:${phase}`),
    );
  });

  test("says the engine could not start and starts it again on Retry", async ({ page }) => {
    // Every attempt (the first start and the engine client's own restarts) is refused the wasm.
    await page.route(WASM, (route) => route.abort());
    await page.goto("/");
    const status = page.getByTestId("engine-status");
    await expect(status).toContainText("The drawing engine could not start.", {
      timeout: ENGINE_READY_TIMEOUT_MS,
    });
    await expect(canvasHost(page)).toHaveAttribute("data-engine", "failed");
    await page.unroute(WASM);
    await status.getByRole("button", { name: "Retry" }).click();
    await waitForEngineReady(page);
    await expect(status).toHaveCount(0);
    await typeCommand(page, "circle 0,0 5");
    await expect.poll(() => entities(page)).toBe(1);
  });
});
