import { type RecentEntry, sanitizeEntries } from "./model.ts";

/**
 * A file handle as the File System Access API gives one. Only what recent files need: the name, the file
 * itself, and the permission calls (Chromium; absent elsewhere, where there are no handles at all).
 */
export interface RecentHandle {
  readonly kind: "file";
  readonly name: string;
  getFile(): Promise<File>;
  isSameEntry?(other: FileSystemHandle): Promise<boolean>;
  queryPermission?(descriptor: { mode: "read" | "readwrite" }): Promise<PermissionState>;
  requestPermission?(descriptor: { mode: "read" | "readwrite" }): Promise<PermissionState>;
}

/**
 * Where the recent list lives. The list (names and timestamps) is small and always readable; handles are
 * structured-cloneable objects that only IndexedDB can keep. File contents are never stored here.
 */
export interface RecentBackend {
  readEntries(): Promise<RecentEntry[]>;
  writeEntries(entries: readonly RecentEntry[]): Promise<void>;
  /** Keeps a handle under `id`; resolves `false` when it could not be stored. */
  putHandle(id: string, handle: RecentHandle): Promise<boolean>;
  getHandle(id: string): Promise<RecentHandle | undefined>;
  deleteHandles(ids: readonly string[]): Promise<void>;
  /** Every id with a stored handle (to find handles whose entry is gone). */
  handleIds(): Promise<string[]>;
}

/** The namespace of everything BidCad keeps in the browser. */
export const NAMESPACE = "bidcad:";
const LIST_KEY = `${NAMESPACE}recent`;
const DB_NAME = `${NAMESPACE}recent`;
const STORE = "handles";
const VERSION = 1;

function readStorage(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Not remembered; the in-memory list keeps working.
  }
}

function openDatabase(): Promise<IDBDatabase | null> {
  return new Promise((resolve) => {
    let request: IDBOpenDBRequest;
    try {
      request = indexedDB.open(DB_NAME, VERSION);
    } catch {
      resolve(null);
      return;
    }
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains(STORE)) request.result.createObjectStore(STORE);
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => resolve(null);
    request.onblocked = () => resolve(null);
  });
}

/** Runs `work` in one transaction of the handle store; resolves `fallback` when IndexedDB does not work. */
async function inStore<T>(
  mode: IDBTransactionMode,
  fallback: T,
  work: (store: IDBObjectStore) => IDBRequest | null,
  result: (request: IDBRequest | null) => T,
): Promise<T> {
  const db = await openDatabase();
  if (db === null) return fallback;
  return new Promise<T>((resolve) => {
    try {
      const tx = db.transaction(STORE, mode);
      const request = work(tx.objectStore(STORE));
      tx.oncomplete = () => {
        db.close();
        resolve(result(request));
      };
      tx.onerror = tx.onabort = () => {
        db.close();
        resolve(fallback);
      };
    } catch {
      db.close();
      resolve(fallback);
    }
  });
}

/** The list in `localStorage` and the handles in IndexedDB, both under the `bidcad:` namespace. */
export function browserRecentBackend(): RecentBackend {
  return {
    readEntries: () => {
      const text = readStorage(LIST_KEY);
      if (text === null) return Promise.resolve([]);
      try {
        return Promise.resolve(sanitizeEntries(JSON.parse(text)));
      } catch {
        return Promise.resolve([]);
      }
    },
    writeEntries: (entries) => {
      writeStorage(LIST_KEY, JSON.stringify({ version: 1, entries }));
      return Promise.resolve();
    },
    putHandle: (id, handle) =>
      inStore(
        "readwrite",
        false,
        (store) => store.put(handle, id),
        () => true,
      ),
    getHandle: (id) =>
      inStore<RecentHandle | undefined>(
        "readonly",
        undefined,
        (store) => store.get(id),
        (request) => {
          const value: unknown = request?.result;
          return typeof value === "object" && value !== null && "getFile" in value
            ? (value as RecentHandle)
            : undefined;
        },
      ),
    deleteHandles: async (ids) => {
      if (ids.length === 0) return;
      await inStore(
        "readwrite",
        undefined,
        (store) => {
          for (const id of ids) store.delete(id);
          return null;
        },
        () => undefined,
      );
    },
    handleIds: () =>
      inStore<string[]>(
        "readonly",
        [],
        (store) => store.getAllKeys(),
        (request) =>
          Array.isArray(request?.result) ? request.result.filter((k) => typeof k === "string") : [],
      ),
  };
}

/** Nothing is kept past the page (tests, and hosts that do not want recent files remembered). */
export function memoryRecentBackend(): RecentBackend {
  let entries: RecentEntry[] = [];
  const handles = new Map<string, RecentHandle>();
  return {
    readEntries: () => Promise.resolve([...entries]),
    writeEntries: (next) => {
      entries = [...next];
      return Promise.resolve();
    },
    putHandle: (id, handle) => {
      handles.set(id, handle);
      return Promise.resolve(true);
    },
    getHandle: (id) => Promise.resolve(handles.get(id)),
    deleteHandles: (ids) => {
      for (const id of ids) handles.delete(id);
      return Promise.resolve();
    },
    handleIds: () => Promise.resolve([...handles.keys()]),
  };
}
