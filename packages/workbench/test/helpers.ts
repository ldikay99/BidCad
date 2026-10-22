import { STORAGE_KEY } from "../src/state/ui.ts";

/** Forgets every stored preference so a test starts from the defaults. */
export function resetStorage(): void {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // Storage may be blocked; the tests then run from the defaults anyway.
  }
}

/** The preferences as persisted by the workbench, or `null` when nothing was stored. */
export function storedUi(): { version: number; state: Record<string, unknown> } | null {
  const raw = localStorage.getItem(STORAGE_KEY);
  return raw === null ? null : JSON.parse(raw);
}
