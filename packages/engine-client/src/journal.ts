import type { CanvasTheme, Committed, JsonValue } from "@bidcad/protocol";

/**
 * The recovery journal (ADR-0005): the last snapshot of every open drawing plus, in order, what
 * changed since. Recovery loads the snapshot into a fresh worker and replays the entries; the
 * engine is deterministic, so the drawings come back as they were.
 */
export type JournalEntry =
  /** A file opened since the snapshot (its bytes, copied before they were transferred). */
  | { kind: "open"; name: string; title?: string; bytes: ArrayBuffer }
  /** A completed state-changing command (`StateDelta.committed`). */
  | { kind: "committed"; record: Committed }
  /** Session settings changed outside a command (`settings.set`). */
  | { kind: "settings"; values: JsonValue; theme?: CanvasTheme };

export interface JournalSnapshotDoc {
  name: string;
  title: string;
  dirty: boolean;
  bytes: ArrayBuffer;
}

export interface JournalSnapshot {
  /** Entries with a sequence number up to this one are part of the snapshot. */
  at: number;
  /** When it was taken (ms since the epoch). */
  time: number;
  /** The active document's index, `null` when none was open. */
  active: number | null;
  docs: JournalSnapshotDoc[];
}

export interface JournalContents {
  snapshot: JournalSnapshot | null;
  entries: Array<{ seq: number; entry: JournalEntry }>;
}

/** Where the journal lives. Calls are applied in the order they are made. */
export interface Journal {
  append(seq: number, entry: JournalEntry): Promise<void>;
  /** Store the snapshot and drop the entries it covers (`seq <= snapshot.at`). */
  writeSnapshot(snapshot: JournalSnapshot): Promise<void>;
  load(): Promise<JournalContents>;
  clear(): Promise<void>;
  close(): void;
}

/** A journal in memory (tests, and browsers without IndexedDB: recovery within the page only). */
export function memoryJournal(): Journal {
  let snapshot: JournalSnapshot | null = null;
  let entries: Array<{ seq: number; entry: JournalEntry }> = [];
  return {
    append(seq, entry) {
      entries.push({ seq, entry });
      return Promise.resolve();
    },
    writeSnapshot(s) {
      snapshot = s;
      entries = entries.filter((e) => e.seq > s.at);
      return Promise.resolve();
    },
    load() {
      return Promise.resolve({ snapshot, entries: [...entries] });
    },
    clear() {
      snapshot = null;
      entries = [];
      return Promise.resolve();
    },
    close() {},
  };
}

const ENTRIES = "entries";
const SNAPSHOT = "snapshot";
const SNAPSHOT_KEY = "current";

function promised<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error ?? new Error("IndexedDB request failed"));
  });
}

function done(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error ?? new Error("IndexedDB transaction failed"));
    tx.onabort = () => reject(tx.error ?? new Error("IndexedDB transaction aborted"));
  });
}

function openDb(name: string): Promise<IDBDatabase> {
  const r = indexedDB.open(name, 1);
  r.onupgradeneeded = () => {
    const db = r.result;
    if (!db.objectStoreNames.contains(ENTRIES)) db.createObjectStore(ENTRIES, { keyPath: "seq" });
    if (!db.objectStoreNames.contains(SNAPSHOT)) db.createObjectStore(SNAPSHOT);
  };
  return promised(r);
}

/** A journal in IndexedDB (`name` is the database). Operations are serialized. */
export function indexedDbJournal(name = "bidcad-journal"): Journal {
  const db = openDb(name);
  let chain: Promise<unknown> = Promise.resolve();
  const queue = <T>(op: (db: IDBDatabase) => Promise<T>): Promise<T> => {
    const next = chain.then(() => db.then(op));
    chain = next.catch(() => undefined);
    return next;
  };
  return {
    append(seq, entry) {
      return queue(async (d) => {
        const tx = d.transaction(ENTRIES, "readwrite");
        tx.objectStore(ENTRIES).put({ seq, entry });
        await done(tx);
      });
    },
    writeSnapshot(s) {
      return queue(async (d) => {
        const tx = d.transaction([ENTRIES, SNAPSHOT], "readwrite");
        tx.objectStore(SNAPSHOT).put(s, SNAPSHOT_KEY);
        tx.objectStore(ENTRIES).delete(IDBKeyRange.upperBound(s.at));
        await done(tx);
      });
    },
    load() {
      return queue(async (d) => {
        const tx = d.transaction([ENTRIES, SNAPSHOT], "readonly");
        const finished = done(tx);
        const snap = promised<JournalSnapshot | undefined>(tx.objectStore(SNAPSHOT).get(SNAPSHOT_KEY));
        const all = promised<Array<{ seq: number; entry: JournalEntry }>>(tx.objectStore(ENTRIES).getAll());
        const [snapshot, entries] = await Promise.all([snap, all]);
        await finished;
        return { snapshot: snapshot ?? null, entries: entries.sort((a, b) => a.seq - b.seq) };
      });
    },
    clear() {
      return queue(async (d) => {
        const tx = d.transaction([ENTRIES, SNAPSHOT], "readwrite");
        tx.objectStore(ENTRIES).clear();
        tx.objectStore(SNAPSHOT).clear();
        await done(tx);
      });
    },
    close() {
      void db.then((d) => d.close()).catch(() => undefined);
    },
  };
}

/** Ask the browser to keep this origin's storage under pressure (main thread only). */
export async function requestPersistentStorage(): Promise<boolean> {
  try {
    if (typeof navigator === "undefined" || !navigator.storage?.persist) return false;
    if (await navigator.storage.persisted()) return true;
    return await navigator.storage.persist();
  } catch {
    return false;
  }
}
