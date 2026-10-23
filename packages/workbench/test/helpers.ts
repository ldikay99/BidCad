import { STORAGE_KEY } from "../src/state/ui.ts";

/** Forgets every stored preference (and the recent files) so a test starts from the defaults. */
export function resetStorage(): void {
  try {
    localStorage.removeItem(STORAGE_KEY);
    localStorage.removeItem("bidcad:recent");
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

/** The preferences as persisted by the workbench, or `null` when nothing was stored. */
export function storedUi(): { version: number; state: Record<string, unknown> } | null {
  const raw = localStorage.getItem(STORAGE_KEY);
  return raw === null ? null : JSON.parse(raw);
}
