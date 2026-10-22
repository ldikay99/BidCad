// Driving the workbench like a person: the command line, the canvas, the status bar. Waits are on
// what the page shows (the engine state the canvas host mirrors in data attributes), never on time.
import { expect, type Locator, type Page } from "@playwright/test";

export function canvasHost(page: Page): Locator {
  return page.getByTestId("canvas-host");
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
  await expect(canvasHost(page)).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });
  await expect(page.getByRole("tab", { name: /Drawing/ })).toBeVisible();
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
