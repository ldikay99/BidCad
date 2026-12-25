import { screen, waitFor } from "@testing-library/react";
import { expect } from "vitest";
import { STORAGE_KEY } from "../src/state/ui.ts";
import { HANDLE_STORAGE_KEY } from "../src/workbench/three/handlePrefs.ts";
import { TIMELINE_STORAGE_KEY } from "../src/workbench/three/timeline/prefs.ts";

/** Forgets every stored preference (and the recent files) so a test starts from the defaults. */
export function resetStorage(): void {
  try {
    localStorage.removeItem(STORAGE_KEY);
    localStorage.removeItem("bidcad:recent");
    localStorage.removeItem(TIMELINE_STORAGE_KEY);
    localStorage.removeItem(HANDLE_STORAGE_KEY);
  } catch {
    // Storage may be blocked; the tests then run from the defaults anyway.
  }
  try {
    // The stored file handles of the recent list; deleting is queued behind any open connection.
    indexedDB.deleteDatabase("bidcad:recent");
  } catch {
    // No IndexedDB: there is nothing to forget.
  }
}

/**
 * Waits for the colour picker's own chunk to fill the popover of a swatch (the popover itself opens at once,
 * with an empty frame of the picker's width). Returns the popover.
 */
export async function pickerLoaded(popover: HTMLElement): Promise<HTMLElement> {
  await waitFor(() => expect(popover.querySelector("[data-loading]")).toBeNull());
  return popover;
}

/** The preferences as persisted by the workbench, or `null` when nothing was stored. */
export function storedUi(): { version: number; state: Record<string, unknown> } | null {
  const raw = localStorage.getItem(STORAGE_KEY);
  return raw === null ? null : JSON.parse(raw);
}

/** How long a dialog may take to appear: its code is loaded the first time it opens, which is slow on a busy machine. */
export const DIALOG_TIMEOUT = 15_000;

/**
 * Waits for a dialog to open. Every dialog is a lazily loaded chunk, so the first opening in a run can take
 * far longer than Testing Library's default wait; every test that waits for a dialog uses this one helper.
 */
export async function findDialog(name?: string | RegExp): Promise<HTMLElement> {
  const dialog = await screen.findByRole("dialog", name === undefined ? {} : { name }, {
    timeout: DIALOG_TIMEOUT,
  });
  // The menu that opened the dialog blocks pointer input on the page until it has finished closing; on a busy
  // machine that outlasts the dialog's appearance, so wait until the dialog takes clicks.
  await waitFor(() => expect(getComputedStyle(dialog).pointerEvents).not.toBe("none"), {
    timeout: DIALOG_TIMEOUT,
  });
  return dialog;
}

/**
 * Waits for a dialog shown as a phone sheet. Resizing to a phone replaces the desktop dialog with a new sheet
 * element, so a plain lookup right after the resize can return the old, detached dialog.
 */
export async function findSheet(name: string | RegExp): Promise<HTMLElement> {
  return waitFor(
    () => {
      const found = screen.getByRole("dialog", { name });
      expect(found.classList.contains("bc-sheet")).toBe(true);
      return found;
    },
    { timeout: DIALOG_TIMEOUT },
  );
}

/**
 * Waits for the menu item that opens a dialog. Against the real engine the menus are built from the command
 * registry as it arrives, so the item can also take long to show on a busy machine.
 */
export function findMenuItem(name: string | RegExp): Promise<HTMLElement> {
  return screen.findByRole("menuitem", { name }, { timeout: DIALOG_TIMEOUT });
}
