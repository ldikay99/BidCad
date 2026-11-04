/**
 * Recently used local files: what is remembered about one (never its contents), and how the list changes
 * when a file is opened or saved. Pure functions over plain data; persistence lives in `backend.ts`.
 */

/** One remembered file. */
export interface RecentEntry {
  /** Stable key (also the key of its File System Access handle in IndexedDB). */
  id: string;
  /** The file name with its extension. */
  name: string;
  /** When it was last opened (ms since the epoch). */
  openedAt: number;
  /** When it was last saved from BidCad, or `null`. */
  savedAt: number | null;
  /** A File System Access handle is stored, so it can be reopened without the picker. */
  handle: boolean;
}

/** The list keeps this many files, newest first. */
export const RECENT_LIMIT = 12;

const MAX_NAME = 255;

/** What is recorded when a file is opened or saved. */
export interface RecentEvent {
  name: string;
  /** A handle is available for it (the id of the entry that already holds the same file, if known). */
  handle: boolean;
  how: "opened" | "saved";
  at: number;
  /** The id of an entry known to be the same file (same handle); else the file name decides. */
  sameAs?: string | undefined;
}

let counter = 0;

/** A new entry id: unique within this browser profile. */
export function newRecentId(at: number): string {
  counter += 1;
  return `${at.toString(36)}-${counter.toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

/** Keeps only valid entries from untrusted persisted data (a different version, a hand-edited value). */
export function sanitizeEntries(raw: unknown): RecentEntry[] {
  if (typeof raw !== "object" || raw === null) return [];
  const list = (raw as { entries?: unknown }).entries;
  if (!Array.isArray(list)) return [];
  const out: RecentEntry[] = [];
  const seen = new Set<string>();
  for (const item of list) {
    if (typeof item !== "object" || item === null) continue;
    const e = item as Record<string, unknown>;
    const { id, name, openedAt, savedAt, handle } = e;
    if (typeof id !== "string" || id === "" || id.length > 64 || seen.has(id)) continue;
    if (typeof name !== "string" || name === "" || name.length > MAX_NAME) continue;
    if (typeof openedAt !== "number" || !Number.isFinite(openedAt)) continue;
    seen.add(id);
    out.push({
      id,
      name,
      openedAt,
      savedAt: typeof savedAt === "number" && Number.isFinite(savedAt) ? savedAt : null,
      handle: handle === true,
    });
    if (out.length >= RECENT_LIMIT) break;
  }
  return out;
}

/** The moment an entry was last used, for ordering and display. */
export function lastUsed(entry: RecentEntry): number {
  return Math.max(entry.openedAt, entry.savedAt ?? 0);
}

/**
 * The list after `event`: the file moves to the front (a new entry, or the one it matches), keeping what
 * is known about it; the list is cut to `RECENT_LIMIT`. The order is the position in the list, never the
 * timestamps, so equal or backwards clocks cannot reorder it. Returns the new list and the ids that dropped out
 * (their handles can be deleted).
 */
export function record(
  entries: readonly RecentEntry[],
  event: RecentEvent,
  id: string = newRecentId(event.at),
): { entries: RecentEntry[]; dropped: string[] } {
  const name = event.name.slice(0, MAX_NAME);
  // The list is ordered by position, so the stamps follow it: never older than any entry behind it (a clock
  // that went backwards must not make the newest file look older than the rest).
  const at = entries.reduce((latest, e) => Math.max(latest, lastUsed(e)), event.at);
  const lower = name.toLowerCase();
  const same =
    (event.sameAs === undefined ? undefined : entries.find((e) => e.id === event.sameAs)) ??
    entries.find(
      (e) => e.name.toLowerCase() === lower && !(e.handle && event.handle && e.id !== event.sameAs),
    );
  const base: RecentEntry = same ?? { id, name, openedAt: at, savedAt: null, handle: false };
  const next: RecentEntry = {
    ...base,
    name,
    openedAt: event.how === "opened" ? at : base.openedAt,
    savedAt: event.how === "saved" ? at : base.savedAt,
    // A file that was found again through the picker (no handle) keeps the handle it already had.
    handle: event.handle || base.handle,
  };
  const rest = entries.filter((e) => e.id !== base.id);
  const all = [next, ...rest];
  const kept = all.slice(0, RECENT_LIMIT);
  return { entries: kept, dropped: all.slice(RECENT_LIMIT).map((e) => e.id) };
}

/** The list without one entry. */
export function remove(entries: readonly RecentEntry[], id: string): RecentEntry[] {
  return entries.filter((e) => e.id !== id);
}
