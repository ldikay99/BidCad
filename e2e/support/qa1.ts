// Shared helpers of the QA-1 exploratory-regression specs (e2e/specs/qa1). Every spec there asserts the
// EXPECTED behaviour of a bug found by exploratory testing and is registered with `bug(...)`, which is
// `test.fixme` by default: the suite stays green while the bug is tracked. Set QA1_RUN_FIXME=1 to run them
// for real (they must fail until the named issue is fixed); remove `bug` in favour of `test` when it is.
import { expect, type Locator, type Page, test } from "@playwright/test";
import { DIALOG_LOADING_TIMEOUT_MS, waitForEngineReady } from "./workbench.ts";

export const bug = process.env.QA1_RUN_FIXME === "1" ? test : test.fixme;

/** Opens `Menu > Item > ...` by accessible names (exact), like a person clicking through. */
export async function clickMenu(page: Page, path: readonly string[]): Promise<void> {
  const [menu, ...items] = path;
  if (menu === undefined) throw new Error("empty menu path");
  await page.getByRole("menubar").getByRole("menuitem", { name: menu, exact: true }).click();
  for (const [i, item] of items.entries()) {
    // Pin the menu by position: once a submenu opens, `last()` would point at the submenu instead.
    await expect(page.getByRole("menu")).toHaveCount(i + 1);
    const entry = page.getByRole("menu").nth(i).getByRole("menuitem", { name: item, exact: true });
    if (i < items.length - 1) {
      // A submenu opens on pointer movement; Firefox can take a single synthetic move while the parent menu is
      // still opening and keep the submenu shut. A person moves again or uses the keyboard: do the latter.
      await entry.hover();
      const opened = await expect(entry)
        .toHaveAttribute("aria-expanded", "true", { timeout: 2_000 })
        .then(() => true)
        .catch(() => false);
      if (!opened) {
        await entry.focus();
        await page.keyboard.press("ArrowRight");
        await expect(entry).toHaveAttribute("aria-expanded", "true");
      }
    } else await entry.click();
  }
}

/** The text of the command history (the floating command line's log). */
export async function historyText(page: Page): Promise<string> {
  const lines = await page
    .getByRole("log", { name: /Command history/ })
    .locator("p")
    .allTextContents();
  return lines.join("\n").trim();
}

/** The Properties palette region. */
export function propertiesPalette(page: Page): Locator {
  return page.getByRole("region", { name: /^Properties$/ });
}

/**
 * Waits for a dialog and for its engine-fed content ("Loading…" gone). The dialog itself may be a chunk loaded
 * on first use, so it gets the same allowance to appear.
 */
export async function dialogReady(page: Page, name: string | RegExp): Promise<Locator> {
  const dialog = page.getByRole("dialog", { name });
  await expect(dialog).toBeVisible({ timeout: DIALOG_LOADING_TIMEOUT_MS });
  await expect(dialog.getByText(/^Loading…$/)).toHaveCount(0, { timeout: DIALOG_LOADING_TIMEOUT_MS });
  return dialog;
}

/** Waits until the engine has a document and the canvas host mirrors it. */
export async function waitForEngine(page: Page): Promise<void> {
  await waitForEngineReady(page);
}
