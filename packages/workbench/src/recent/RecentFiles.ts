import { createStore, type StoreApi } from "zustand/vanilla";
import { browserRecentBackend, type RecentBackend, type RecentHandle } from "./backend.ts";
import { type RecentEntry, record, remove } from "./model.ts";

export interface RecentState {
  /** Newest first. */
  entries: readonly RecentEntry[];
  /** The persisted list has been read. */
  loaded: boolean;
}

/** What opening an entry again needs from the person. */
export type ReopenResult =
  /** The file, read through its stored handle. */
  | { kind: "file"; file: File; handle: RecentHandle }
  /** No handle was kept (no File System Access API): the person has to pick the file again. */
  | { kind: "pick"; name: string }
  /** The browser (or the person) refused access to the file. */
  | { kind: "denied"; name: string }
  /** The file is gone (moved, renamed or deleted); the entry was removed. */
  | { kind: "missing"; name: string };

/**
 * The recently opened and saved local files of one workbench. Remembers names and timestamps always and
 * File System Access handles where the browser has them; it never stores what a file contains (that is the
 * recovery journal's job and only for drawings that are open).
 */
export class RecentFiles {
  readonly store: StoreApi<RecentState> = createStore<RecentState>()(() => ({ entries: [], loaded: false }));
  readonly #backend: RecentBackend;
  #loading: Promise<void> | null = null;
  /** Writes happen one after the other, so two quick events cannot overwrite each other's list. */
  #queue: Promise<unknown> = Promise.resolve();

  constructor(backend: RecentBackend = browserRecentBackend()) {
    this.#backend = backend;
  }

  /** Reads the persisted list (once) and drops handles whose entry is gone. */
  load(): Promise<void> {
    this.#loading ??= this.#backend.readEntries().then(
      async (entries) => {
        // Entries recorded while loading stay in front of the persisted ones.
        const current = this.store.getState().entries;
        const known = new Set(current.map((e) => e.id));
        this.store.setState({
          entries: [...current, ...entries.filter((e) => !known.has(e.id))],
          loaded: true,
        });
        const live = new Set(this.store.getState().entries.map((e) => e.id));
        const stale = (await this.#backend.handleIds()).filter((id) => !live.has(id));
        await this.#backend.deleteHandles(stale);
      },
      () => this.store.setState({ loaded: true }),
    );
    return this.#loading;
  }

  #enqueue<T>(work: () => Promise<T>): Promise<T> {
    const next = this.#queue.then(work, work);
    this.#queue = next.catch(() => undefined);
    return next;
  }

  /** A file was opened (`how: "opened"`) or saved from BidCad. */
  note(name: string, how: "opened" | "saved", handle?: RecentHandle): Promise<void> {
    // The moment is the request's, not the moment the queue gets to it, so it follows the order of opening.
    const at = Date.now();
    return this.#enqueue(async () => {
      await this.load();
      const before = this.store.getState().entries;
      const sameAs = handle === undefined ? undefined : await this.#sameEntry(before, handle);
      const { entries, dropped } = record(before, { name, handle: handle !== undefined, how, at, sameAs });
      const id = entries[0]?.id;
      let stored = false;
      if (handle !== undefined && id !== undefined) stored = await this.#backend.putHandle(id, handle);
      // A handle IndexedDB would not keep leaves the entry as a name that has to be picked again.
      const first = entries[0];
      const lost = first !== undefined && handle !== undefined && !stored && sameAs === undefined;
      const next = lost ? [{ ...first, handle: false }, ...entries.slice(1)] : entries;
      this.store.setState({ entries: next });
      await this.#backend.writeEntries(next);
      await this.#backend.deleteHandles(dropped);
    });
  }

  /** The entry whose stored handle points at the same file as `handle`. */
  async #sameEntry(entries: readonly RecentEntry[], handle: RecentHandle): Promise<string | undefined> {
    if (handle.isSameEntry === undefined) return undefined;
    for (const entry of entries) {
      if (!entry.handle) continue;
      const stored = await this.#backend.getHandle(entry.id);
      if (stored === undefined) continue;
      try {
        // A stored handle is a real file handle (or a stand-in with the same shape).
        if (await handle.isSameEntry(stored as unknown as FileSystemHandle)) return entry.id;
      } catch {
        // A handle that cannot be compared is a different file.
      }
    }
    return undefined;
  }

  /** Forgets one file. */
  forget(id: string): Promise<void> {
    return this.#enqueue(async () => {
      const next = remove(this.store.getState().entries, id);
      this.store.setState({ entries: next });
      await this.#backend.writeEntries(next);
      await this.#backend.deleteHandles([id]);
    });
  }

  /** Forgets every file. */
  clear(): Promise<void> {
    return this.#enqueue(async () => {
      const ids = this.store.getState().entries.map((e) => e.id);
      this.store.setState({ entries: [] });
      await this.#backend.writeEntries([]);
      await this.#backend.deleteHandles(ids);
    });
  }

  /**
   * Gets a remembered file ready to open: its handle, the person's permission to read it (asked for when
   * the browser forgot it; this must run from a click), and the file. Never throws.
   */
  async reopen(id: string): Promise<ReopenResult | null> {
    await this.load();
    const entry = this.store.getState().entries.find((e) => e.id === id);
    if (entry === undefined) return null;
    const handle = entry.handle ? await this.#backend.getHandle(id) : undefined;
    if (handle === undefined) return { kind: "pick", name: entry.name };
    try {
      if (handle.queryPermission !== undefined) {
        let state = await handle.queryPermission({ mode: "read" });
        if (state === "prompt" && handle.requestPermission !== undefined) {
          state = await handle.requestPermission({ mode: "read" });
        }
        if (state !== "granted") return { kind: "denied", name: entry.name };
      }
      return { kind: "file", file: await handle.getFile(), handle };
    } catch (e) {
      if (e instanceof DOMException && (e.name === "NotFoundError" || e.name === "NotReadableError")) {
        await this.forget(id);
        return { kind: "missing", name: entry.name };
      }
      if (e instanceof DOMException && e.name === "NotAllowedError")
        return { kind: "denied", name: entry.name };
      await this.forget(id);
      return { kind: "missing", name: entry.name };
    }
  }
}
