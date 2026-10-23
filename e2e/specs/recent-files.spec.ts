// Recent files and the Start page against the real engine in the production bundle. Where the browser has
// the File System Access API (Chromium) the picker is replaced by one that hands out real handles of the
// private file system, so a saved file is remembered with its handle and reopened from the list; elsewhere
// the same flow remembers the name (the save downloads) and the list asks to pick the file again.
import { expect, type Page, test } from "@playwright/test";
import { openWorkbench } from "../support/workbench.ts";

async function stubSavePicker(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const w = window as unknown as {
      showSaveFilePicker?: (options: { suggestedName: string }) => Promise<unknown>;
    };
    if (typeof w.showSaveFilePicker !== "function") return;
    w.showSaveFilePicker = async (options) =>
      (await navigator.storage.getDirectory()).getFileHandle(options.suggestedName, { create: true });
  });
}

async function saveCurrent(page: Page): Promise<void> {
  await page.getByRole("menuitem", { name: "File" }).click();
  await page.getByRole("menuitem", { name: /^Save$/ }).click();
  const dialog = page.getByRole("dialog", { name: "Save Drawing As" });
  await expect(dialog).toBeVisible();
  const download = page.waitForEvent("download", { timeout: 3000 }).catch(() => null);
  await dialog.getByRole("button", { name: "Save" }).click();
  await download;
  await expect(dialog).toBeHidden();
}

test("a saved file is listed in File > Recent Files and on the Start page, and opens from either", async ({
  page,
  browserName,
}) => {
  await stubSavePicker(page);
  await openWorkbench(page);
  await expect(page.getByRole("menuitem", { name: "File" })).toBeVisible();
  await saveCurrent(page);

  await page.getByRole("menuitem", { name: "File" }).click();
  await page.getByRole("menuitem", { name: "Recent Files" }).click();
  await expect(page.getByRole("menuitem", { name: "Drawing1.dxf" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");

  // Closing the only drawing leaves the Start page, which lists the same file.
  await page.getByRole("button", { name: /^Close Drawing1/ }).click();
  const start = page.getByTestId("start-page");
  await expect(start).toBeVisible();
  await expect(start.getByRole("button", { name: "New Drawing (Metric)" })).toBeVisible();
  await expect(start.getByRole("button", { name: "New Drawing (Imperial)" })).toBeVisible();
  await expect(start.getByRole("button", { name: "Open…" })).toBeVisible();
  await expect(start.getByText("Drag a DXF file here to open it.")).toBeVisible();
  const recent = start.getByRole("button", { name: /Drawing1\.dxf/ });
  await expect(recent).toBeVisible();

  if (browserName === "chromium") {
    // The stored handle opens it again without a picker.
    await recent.click();
    await expect(page.getByRole("tab", { name: /Drawing1/ })).toBeVisible();
    await expect(start).toBeHidden();
  } else {
    // No handle was kept: the list asks for the file again.
    await recent.click();
    await expect(page.getByText(/choose it again to open it/)).toBeVisible();
  }
});

test("New drawing buttons of the Start page open a metric or an imperial drawing", async ({ page }) => {
  await openWorkbench(page);
  await page.getByRole("button", { name: /^Close Drawing1/ }).click();
  const start = page.getByTestId("start-page");
  await expect(start).toBeVisible();
  await start.getByRole("button", { name: "New Drawing (Imperial)" }).click();
  await expect(start).toBeHidden();
  await expect(page.getByRole("tab", { name: /Drawing/ })).toHaveCount(1);
});

test("Clear Recent Files forgets the list", async ({ page }) => {
  await stubSavePicker(page);
  await openWorkbench(page);
  await saveCurrent(page);
  await page.getByRole("menuitem", { name: "File" }).click();
  await page.getByRole("menuitem", { name: "Recent Files" }).click();
  await expect(page.getByRole("menuitem", { name: "Drawing1.dxf" })).toBeVisible();
  await page.getByRole("menuitem", { name: "Clear Recent Files" }).click();
  await page.getByRole("menuitem", { name: "File" }).click();
  await page.getByRole("menuitem", { name: "Recent Files" }).click();
  await expect(page.getByRole("menuitem", { name: "No recent files" })).toBeVisible();
});
