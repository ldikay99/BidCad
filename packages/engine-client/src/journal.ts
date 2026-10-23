import type { CanvasTheme, Committed, JsonValue } from "@bidcad/protocol";

/**
 * The recovery journal (ADR-0005): the last snapshot of every open drawing plus, in order, what
 * changed since. Recovery loads the snapshot into a fresh worker and replays the entries; the
 * engine is deterministic, so the drawings come back as they were.
 *
 * Besides the drawings, the engine's environment matters for replay: the files mounted in its
 * virtual filesystem (an xref, a LISP file, a template a command reads) and the fonts registered
 * (text layout). Those entries are not dropped by a snapshot but folded into the snapshot's
 * environment (`JournalContents.env`), compacted to the operations that still matter, and replayed
 * first.
 */
export type JournalEntry =
  /** A file opened since the snapshot (its bytes, copied before they were transferred). */
  | { kind: "open"; name: string; title?: string; bytes: ArrayBuffer }
  /** A completed state-changing command (`StateDelta.committed`). */
  | { kind: "committed"; record: Committed }
  /** Session settings changed outside a command (`settings.set`). */
  | { kind: "settings"; values: JsonValue; theme?: CanvasTheme }
  /** A font registered (`fonts.register`): its URL when it can be fetched again, else its bytes. */
  | { kind: "font"; name: string; aliases: string[]; url?: string; bytes?: ArrayBuffer }
  /** A file mounted in the virtual filesystem (`vfs.put`). */
  | { kind: "vfsPut"; path: string; bytes: ArrayBuffer }
  /** A file or folder removed from it (`vfs.remove`). */
  | { kind: "vfsRemove"; path: string }
  /** A folder made in it (`vfs.mkdir`). */
  | { kind: "vfsMkdir"; path: string };

/** Entries that change the engine's environment rather than a drawing. */
export type EnvEntry = Extract<JournalEntry, { kind: "font" | "vfsPut" | "vfsRemove" | "vfsMkdir" }>;

export interface JournalSnapshotDoc {
  name: string;
  title: string;
  dirty: boolean;
  bytes: ArrayBuffer;
  /** Its path in the virtual filesystem, when it was opened from a mounted file. */
  path?: string;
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

export interface JournalRecord<E extends JournalEntry = JournalEntry> {
  seq: number;
  entry: E;
}

export interface JournalContents {
  snapshot: JournalSnapshot | null;
  /** The environment as of the snapshot (fonts and mounted files), in order: replayed first. */
  env: Array<JournalRecord<EnvEntry>>;
  /** What happened after the snapshot, in order. */
  entries: JournalRecord[];
}

/** Where the journal lives. Calls are applied in the order they are made. */
export interface Journal {
  append(seq: number, entry: JournalEntry): Promise<void>;
  /**
   * Store the snapshot, fold the environment entries it covers (`seq <= snapshot.at`) into the
   * environment, and drop every entry it covers.
   */
  writeSnapshot(snapshot: JournalSnapshot): Promise<void>;
  load(): Promise<JournalContents>;
  clear(): Promise<void>;
  close(): void;
}

export function isEnvEntry(e: JournalEntry): e is EnvEntry {
  return e.kind === "font" || e.kind === "vfsPut" || e.kind === "vfsRemove" || e.kind === "vfsMkdir";
}

/**
 * A virtual-filesystem path as the engine compares paths: either separator, `.` and empty parts
 * dropped, `..` resolved, without regard to case. `null` when the engine would refuse it (its
 * entries are then kept as they are).
 */
export function vfsKey(path: string): string | null {
  const parts: string[] = [];
  for (const c of path.trim().split(/[/\\]/)) {
    if (c === "" || c === ".") continue;
    if (c === "..") {
      if (parts.pop() === undefined) return null;
      continue;
    }
    parts.push(c);
  }
  return parts.join("/").toLowerCase();
}

/** A font name as the engine's registry keys it (lower case, without the file extension). */
export function fontKey(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/\.(ttf|otf|ttc|otc)$/, "");
}

/**
 * The environment after `added` (in order) on top of `env`: only the operations that still affect
 * the result, in their order. A file put again replaces its earlier put; a removal drops what it
 * removes (and itself: replay starts from an empty filesystem); a font registered again under the
 * same name replaces the earlier registration.
 */
export function foldEnv<R extends JournalRecord<EnvEntry>>(env: readonly R[], added: readonly R[]): R[] {
  let out = [...env];
  for (const r of added) {
    const e = r.entry;
    switch (e.kind) {
      case "vfsPut":
      case "vfsMkdir": {
        const key = vfsKey(e.path);
        if (key !== null)
          out = out.filter(
            (o) => !(o.entry.kind === e.kind && vfsKey((o.entry as { path: string }).path) === key),
          );
        out.push(r);
        break;
      }
      case "vfsRemove": {
        const key = vfsKey(e.path);
        if (key === null) {
          out.push(r);
          break;
        }
        out = out.filter((o) => {
          if (o.entry.kind !== "vfsPut" && o.entry.kind !== "vfsMkdir") return true;
          const k = vfsKey(o.entry.path);
          return k === null || !(key === "" || k === key || k.startsWith(`${key}/`));
        });
        break;
      }
      case "font": {
        const key = fontKey(e.name);
        out = out.filter((o) => !(o.entry.kind === "font" && fontKey(o.entry.name) === key));
        out.push(r);
        break;
      }
    }
  }
  return out;
}

/** A journal in memory (tests, and browsers without IndexedDB: recovery within the page only). */
export function memoryJournal(): Journal {
  let snapshot: JournalSnapshot | null = null;
  let env: Array<JournalRecord<EnvEntry>> = [];
  let entries: JournalRecord[] = [];
  return {
    append(seq, entry) {
      entries.push({ seq, entry });
      return Promise.resolve();
    },
    writeSnapshot(s) {
      snapshot = s;
      const covered = entries.filter((e) => e.seq <= s.at);
      env = foldEnv(
        env,
        covered.filter((r): r is JournalRecord<EnvEntry> => isEnvEntry(r.entry)),
      );
      entries = entries.filter((e) => e.seq > s.at);
      return Promise.resolve();
    },
    load() {
      return Promise.resolve({ snapshot, env: [...env], entries: [...entries] });
    },
    clear() {
      snapshot = null;
      env = [];
      entries = [];
      return Promise.resolve();
    },
    close() {},
  };
}

const ENTRIES = "entries";
const SNAPSHOT = "snapshot";
const ENV = "env";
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
  // Version 2 adds the environment store (fonts and mounted files kept across snapshots).
  const r = indexedDB.open(name, 2);
  r.onupgradeneeded = () => {
    const db = r.result;
    if (!db.objectStoreNames.contains(ENTRIES)) db.createObjectStore(ENTRIES, { keyPath: "seq" });
    if (!db.objectStoreNames.contains(SNAPSHOT)) db.createObjectStore(SNAPSHOT);
    if (!db.objectStoreNames.contains(ENV)) db.createObjectStore(ENV, { keyPath: "seq" });
  };
  return promised(r);
}

/** The IndexedDB database name of the journal of instance `instanceId`. */
export function journalDatabaseName(instanceId: string): string {
  return `bidcad-journal:${instanceId}`;
}

/**
 * A journal in IndexedDB (`name` is the database; one per engine instance, see
 * `journalDatabaseName`). Operations are serialized. The environment lives in a store of its own,
 * so a snapshot moves only the entries it covers instead of rewriting every mounted file.
 */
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
        const tx = d.transaction([ENTRIES, SNAPSHOT, ENV], "readwrite");
        const finished = done(tx);
        const entries = tx.objectStore(ENTRIES);
        const envStore = tx.objectStore(ENV);
        const [env, covered] = await Promise.all([
          promised<Array<JournalRecord<EnvEntry>>>(envStore.getAll()),
          promised<JournalRecord[]>(entries.getAll(IDBKeyRange.upperBound(s.at))),
        ]);
        const added = covered.filter((r): r is JournalRecord<EnvEntry> => isEnvEntry(r.entry));
        const kept = foldEnv(
          env.sort((a, b) => a.seq - b.seq),
          added.sort((a, b) => a.seq - b.seq),
        );
        const keep = new Set(kept.map((r) => r.seq));
        for (const r of env) if (!keep.has(r.seq)) envStore.delete(r.seq);
        for (const r of added) if (keep.has(r.seq)) envStore.put(r);
        tx.objectStore(SNAPSHOT).put(s, SNAPSHOT_KEY);
        entries.delete(IDBKeyRange.upperBound(s.at));
        await finished;
      });
    },
    load() {
      return queue(async (d) => {
        const tx = d.transaction([ENTRIES, SNAPSHOT, ENV], "readonly");
        const finished = done(tx);
        const snap = promised<JournalSnapshot | undefined>(tx.objectStore(SNAPSHOT).get(SNAPSHOT_KEY));
        const env = promised<Array<JournalRecord<EnvEntry>>>(tx.objectStore(ENV).getAll());
        const all = promised<JournalRecord[]>(tx.objectStore(ENTRIES).getAll());
        const [snapshot, environment, entries] = await Promise.all([snap, env, all]);
        await finished;
        return {
          snapshot: snapshot ?? null,
          env: environment.sort((a, b) => a.seq - b.seq),
          entries: entries.sort((a, b) => a.seq - b.seq),
        };
      });
    },
    clear() {
      return queue(async (d) => {
        const tx = d.transaction([ENTRIES, SNAPSHOT, ENV], "readwrite");
        tx.objectStore(ENTRIES).clear();
        tx.objectStore(SNAPSHOT).clear();
        tx.objectStore(ENV).clear();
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
