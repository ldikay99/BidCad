import { indexedDbJournal, type JournalContents, journalDatabaseName } from "@bidcad/engine-client";

/** What a previous page left in the recovery journal, in terms a person recognises (QA1-024). */
export interface RecoverySummary {
  /** The drawings that come back, by title. Drawings made after the last snapshot with no name of their own are counted, not named. */
  names: readonly string[];
  /** How many drawings come back (named or not). */
  drawings: number;
  /** Unsaved changes made since the last snapshot. */
  changes: number;
  /** When the last snapshot was taken (ms since the epoch), when there was one. */
  savedAt: number | null;
}

/** The summary of a journal's contents; `null` when there is nothing a person would call a drawing. */
export function summarizeJournal(contents: JournalContents): RecoverySummary | null {
  const names: string[] = [];
  const add = (name: string | undefined): boolean => {
    const clean = name?.trim();
    if (clean === undefined || clean === "" || names.includes(clean)) return false;
    names.push(clean);
    return true;
  };
  const snapshotDocs = contents.snapshot?.docs ?? [];
  for (const doc of snapshotDocs) add(doc.title === "" ? doc.name : doc.title);
  let drawings = snapshotDocs.length;
  let changes = 0;
  for (const { entry } of contents.entries) {
    if (entry.kind === "open") {
      if (add(entry.title ?? entry.name)) drawings += 1;
    } else if (entry.kind === "committed") {
      changes += 1;
      // A drawing made after the snapshot has no name of its own yet: it is counted, not named.
      if (entry.record.kind === "execute" && entry.record.id === "new") drawings += 1;
    }
  }
  if (drawings === 0 && changes === 0) return null;
  return { names, drawings, changes, savedAt: contents.snapshot?.time ?? null };
}

/** Reads the journal an engine instance left behind and summarises it; `null` when it cannot be read. */
export async function loadRecoverySummary(instanceId: string): Promise<RecoverySummary | null> {
  const journal = indexedDbJournal(journalDatabaseName(instanceId));
  try {
    return summarizeJournal(await journal.load());
  } catch {
    return null;
  } finally {
    journal.close();
  }
}
