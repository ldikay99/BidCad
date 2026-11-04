// Driving the workbench like a person: the command line, the canvas, the status bar. Waits are on
// what the page shows (the engine state the canvas host mirrors in data attributes), never on time.
import { expect, type Locator, type Page } from "@playwright/test";

export function canvasHost(page: Page): Locator {
  return page.getByTestId("canvas-host");
}

/**
 * How long a test waits for the engine to start, and for the workbench to fill in once it has. The worker
 * fetches and compiles the whole wasm engine first; with the machine loaded by other work and the browser at
 * the lowest priority that takes tens of seconds, longest in Firefox (measured for Q.11d: 20 s from the
 * page's load event to a ready engine, with every startup phase progressing). Every engine readiness wait in
 * e2e/support uses this one value.
 */
export const ENGINE_READY_TIMEOUT_MS = 45_000;

/**
 * How long a dialog may take to appear after the click that opens it, and then to show its engine-fed
 * content ("Loading…" gone): dialogs are loaded on first use, and the worker answers late on a busy machine.
 */
export const DIALOG_LOADING_TIMEOUT_MS = 30_000;

/**
 * Waits until the engine is ready. A start that failed fails at once with what the canvas says (instead of
 * waiting out the timeout); one that did not finish in time says which startup phase it was in and the
 * engine's startup marks, so a slow start can be told apart from a hang.
 */
export async function waitForEngineReady(page: Page): Promise<void> {
  const host = canvasHost(page);
  try {
    await expect(host).toHaveAttribute("data-engine", /^(ready|failed)$/, {
      timeout: ENGINE_READY_TIMEOUT_MS,
    });
  } catch (e) {
    const phase = await host.getAttribute("data-engine-phase", { timeout: 1_000 }).catch(() => null);
    const marks = await page
      .evaluate(() =>
        performance
          .getEntriesByType("mark")
          .filter((m) => m.name.startsWith("bidcad-engine:"))
          .map((m) => `${m.name.slice("bidcad-engine:".length)}@${Math.round(m.startTime)}ms`)
          .join(" "),
      )
      .catch(() => "unavailable");
    throw new Error(
      `The engine was not ready after ${ENGINE_READY_TIMEOUT_MS} ms (startup phase: ${phase ?? "unknown"}; marks: ${marks || "none"}).`,
      { cause: e },
    );
  }
  if ((await host.getAttribute("data-engine")) === "failed") {
    const said = await page
      .getByTestId("engine-status")
      .textContent({ timeout: 1_000 })
      .catch(() => null);
    throw new Error(`The engine could not start: ${(said ?? "").replace(/\s+/g, " ").trim()}`);
  }
}

export function commandLine(page: Page): Locator {
  return page.getByRole("textbox", { name: "Command line" });
}

export function history(page: Page): Locator {
  return page.getByRole("log", { name: "Command history" });
}

/** Opens the app and waits for the engine worker to answer. */
export async function openWorkbench(page: Page): Promise<void> {
  await page.goto("/");
  await waitForEngineReady(page);
  await expect(page.getByRole("tab", { name: /Drawing/ })).toBeVisible({ timeout: ENGINE_READY_TIMEOUT_MS });
}

export async function revision(page: Page): Promise<number> {
  return Number(await canvasHost(page).getAttribute("data-revision"));
}

export async function entities(page: Page): Promise<number> {
  return Number(await canvasHost(page).getAttribute("data-entities"));
}

/** Types at the command line (spaces submit, as at the desktop) and presses Enter. */
export async function typeCommand(page: Page, text: string): Promise<void> {
  await commandLine(page).click();
  await page.keyboard.type(text);
  await page.keyboard.press("Enter");
}

/** A small synthetic drawing: one line (0,0)-(100,0) and one circle at (50,25) r10 on layer 0. */
export const SAMPLE_DXF = [
  "0",
  "SECTION",
  "2",
  "ENTITIES",
  "0",
  "LINE",
  "8",
  "0",
  "10",
  "0.0",
  "20",
  "0.0",
  "30",
  "0.0",
  "11",
  "100.0",
  "21",
  "0.0",
  "31",
  "0.0",
  "0",
  "CIRCLE",
  "8",
  "0",
  "10",
  "50.0",
  "20",
  "25.0",
  "30",
  "0.0",
  "40",
  "10.0",
  "0",
  "ENDSEC",
  "0",
  "EOF",
  "",
].join("\n");
