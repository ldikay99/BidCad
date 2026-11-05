// The person's own fonts in this browser: TrueType / OpenType files and compiled shape fonts (`.shx`)
// they add (from the Fonts manager, or dropped with a drawing) are kept in a per-browser library
// (IndexedDB) and registered with the engine when it starts and when they are added. They never leave
// this computer: nothing here sends them anywhere but the local engine worker.
//
// Storage can fail (private windows, blocked site data, quota): every access is wrapped, and without
// IndexedDB the library lives in memory for the session.

/** What a font file is, from its first bytes. */
export type FontFileKind = "truetype" | "opentype" | "collection" | "shape";

/** Largest font file the library keeps. */
export const MAX_USER_FONT_BYTES = 32 * 1024 * 1024;
/** Most fonts the library keeps. */
export const MAX_USER_FONTS = 64;
/** Most bytes the library keeps in all. */
export const MAX_USER_FONT_LIBRARY_BYTES = 256 * 1024 * 1024;
/** Longest file name kept. */
const MAX_NAME = 200;

/** The start of every compiled shape font file (a format sentinel). */
const SHAPE_SIGNATURE = [0x41, 0x75, 0x74, 0x6f, 0x43, 0x41, 0x44, 0x2d, 0x38, 0x36, 0x20] as const;

/** The kind of font in `bytes`, or `null` when it is not a font BidCad reads. */
export function detectFontKind(bytes: ArrayBuffer | Uint8Array): FontFileKind | null {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (b.length < 12) return null;
  if (SHAPE_SIGNATURE.every((x, i) => b[i] === x)) return "shape";
  const tag = String.fromCharCode(b[0] ?? 0, b[1] ?? 0, b[2] ?? 0, b[3] ?? 0);
  if (tag === "OTTO") return "opentype";
  if (tag === "ttcf") return "collection";
  if (tag === "true" || (b[0] === 0 && b[1] === 1 && b[2] === 0 && b[3] === 0)) return "truetype";
  return null;
}

/** Whether a file name looks like a font file BidCad reads. */
export function isFontFileName(name: string): boolean {
  return /\.(ttf|otf|ttc|otc|shx)$/i.test(name.trim());
}

/** One font of the library (without its bytes). */
export interface UserFont {
  /** The file name, as added (`romans.shx`): the name drawings find it by. */
  readonly name: string;
  readonly kind: FontFileKind;
  readonly size: number;
  /** When it was added (ms since the epoch). */
  readonly added: number;
}

/** Where the library keeps its fonts. */
export interface UserFontStore {
  list(): Promise<UserFont[]>;
  get(name: string): Promise<ArrayBuffer | null>;
  put(font: UserFont, bytes: ArrayBuffer): Promise<void>;
  remove(name: string): Promise<void>;
}

/** A library key: names differ only in case are the same font (drawings ignore case). */
export function userFontKey(name: string): string {
  return name.trim().toLowerCase();
}

/** Library order: by name, ignoring case (the same in every browser and locale). */
function byName(a: UserFont, b: UserFont): number {
  const x = userFontKey(a.name);
  const y = userFontKey(b.name);
  return x < y ? -1 : x > y ? 1 : 0;
}

/** A store that keeps fonts for this session only (no IndexedDB, and in tests). */
export function memoryUserFonts(): UserFontStore {
  const fonts = new Map<string, { font: UserFont; bytes: ArrayBuffer }>();
  return {
    list: async () => [...fonts.values()].map((f) => f.font).sort(byName),
    get: async (name) => fonts.get(userFontKey(name))?.bytes.slice(0) ?? null,
    put: async (font, bytes) => {
      fonts.set(userFontKey(font.name), { font, bytes: bytes.slice(0) });
    },
    remove: async (name) => {
      fonts.delete(userFontKey(name));
    },
  };
}

const DB_VERSION = 1;
const META = "fonts";
const BYTES = "bytes";

function request<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error ?? new Error("IndexedDB request failed"));
  });
}

function done(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? new Error("IndexedDB transaction aborted"));
    tx.onerror = () => reject(tx.error ?? new Error("IndexedDB transaction failed"));
  });
}

function isUserFont(v: unknown): v is UserFont {
  if (typeof v !== "object" || v === null) return false;
  const f = v as Record<string, unknown>;
  return (
    typeof f.name === "string" &&
    typeof f.size === "number" &&
    typeof f.added === "number" &&
    (f.kind === "truetype" || f.kind === "opentype" || f.kind === "collection" || f.kind === "shape")
  );
}

/**
 * The library in IndexedDB (database `bidcad-user-fonts` by default): font descriptions and bytes in
 * two object stores, so listing never reads the bytes. Falls back to memory when IndexedDB is missing
 * or refuses to open.
 */
export function indexedDbUserFonts(dbName = "bidcad-user-fonts"): UserFontStore {
  const factory = (globalThis as { indexedDB?: IDBFactory }).indexedDB;
  if (factory === undefined) return memoryUserFonts();
  let opening: Promise<IDBDatabase | null> | null = null;
  const fallback = memoryUserFonts();
  const open = (): Promise<IDBDatabase | null> => {
    opening ??= new Promise<IDBDatabase | null>((resolve) => {
      try {
        const r = factory.open(dbName, DB_VERSION);
        r.onupgradeneeded = () => {
          const db = r.result;
          if (!db.objectStoreNames.contains(META)) db.createObjectStore(META);
          if (!db.objectStoreNames.contains(BYTES)) db.createObjectStore(BYTES);
        };
        r.onsuccess = () => resolve(r.result);
        r.onerror = () => resolve(null);
        r.onblocked = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
    return opening;
  };
  return {
    async list() {
      const db = await open();
      if (db === null) return fallback.list();
      try {
        const values: unknown[] = await request(db.transaction(META, "readonly").objectStore(META).getAll());
        return values.filter(isUserFont).sort(byName);
      } catch {
        return fallback.list();
      }
    },
    async get(name) {
      const db = await open();
      if (db === null) return fallback.get(name);
      try {
        const v: unknown = await request(
          db.transaction(BYTES, "readonly").objectStore(BYTES).get(userFontKey(name)),
        );
        return v instanceof ArrayBuffer ? v : null;
      } catch {
        return fallback.get(name);
      }
    },
    async put(font, bytes) {
      const db = await open();
      if (db === null) return fallback.put(font, bytes);
      const tx = db.transaction([META, BYTES], "readwrite");
      const key = userFontKey(font.name);
      tx.objectStore(META).put(font, key);
      tx.objectStore(BYTES).put(bytes.slice(0), key);
      await done(tx);
    },
    async remove(name) {
      const db = await open();
      if (db === null) return fallback.remove(name);
      const tx = db.transaction([META, BYTES], "readwrite");
      const key = userFontKey(name);
      tx.objectStore(META).delete(key);
      tx.objectStore(BYTES).delete(key);
      await done(tx);
    },
  };
}

/** What the library needs from the engine: registering a font, and the `fonts.remove` command. */
export interface UserFontEngine {
  registerFont(name: string, bytes: ArrayBuffer, options?: { aliases?: readonly string[] }): Promise<unknown>;
  execute(id: string, params: { name: string }): Promise<unknown>;
}

/** Why a font was not added. */
export type UserFontRefusal = "notAFont" | "tooLarge" | "tooMany" | "engine" | "storage";

export class UserFontError extends Error {
  readonly reason: UserFontRefusal;
  readonly file: string;
  constructor(reason: UserFontRefusal, file: string, detail?: string) {
    super(detail ?? reason);
    this.name = "UserFontError";
    this.reason = reason;
    this.file = file;
  }
}

/** A font file to add: its name and bytes (a `File` from a chooser or a drop has both). */
export interface FontFileInput {
  readonly name: string;
  arrayBuffer(): Promise<ArrayBuffer>;
}

/** The registration name of a library font: its file name without folders. */
function baseName(name: string): string {
  const parts = name.trim().split(/[\\/]/);
  return (parts[parts.length - 1] ?? "").slice(0, MAX_NAME);
}

/**
 * The person's font library: adds and removes fonts (registering them with the engine) and registers
 * the whole library with a newly started engine. Fonts registered here are never sent anywhere else.
 */
export class UserFontLibrary {
  readonly #store: UserFontStore;
  #listeners = new Set<() => void>();

  constructor(store: UserFontStore = indexedDbUserFonts()) {
    this.#store = store;
  }

  /** Called whenever fonts are added or removed. */
  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  #changed(): void {
    for (const l of this.#listeners) {
      try {
        l();
      } catch {
        // A listener's failure is its own.
      }
    }
  }

  /** The fonts kept, by name. */
  async list(): Promise<UserFont[]> {
    try {
      return await this.#store.list();
    } catch {
      return [];
    }
  }

  /**
   * Add a font file: checked (kind and size), registered with the engine (which reads it, so a damaged
   * font is refused before it is kept), then stored. Adding a name again replaces it.
   */
  async add(engine: Pick<UserFontEngine, "registerFont">, file: FontFileInput): Promise<UserFont> {
    const name = baseName(file.name);
    let bytes: ArrayBuffer;
    try {
      bytes = await file.arrayBuffer();
    } catch (e) {
      throw new UserFontError("storage", name, String(e));
    }
    if (bytes.byteLength > MAX_USER_FONT_BYTES) throw new UserFontError("tooLarge", name);
    const kind = detectFontKind(bytes);
    if (kind === null || name === "") throw new UserFontError("notAFont", name);
    const fonts = await this.list();
    const others = fonts.filter((f) => userFontKey(f.name) !== userFontKey(name));
    const total = others.reduce((n, f) => n + f.size, 0);
    if (others.length >= MAX_USER_FONTS || total + bytes.byteLength > MAX_USER_FONT_LIBRARY_BYTES) {
      throw new UserFontError("tooMany", name);
    }
    try {
      // The engine takes a transferred copy; the library keeps its own.
      await engine.registerFont(name, bytes.slice(0));
    } catch (e) {
      throw new UserFontError("engine", name, e instanceof Error ? e.message : String(e));
    }
    const font: UserFont = { name, kind, size: bytes.byteLength, added: Date.now() };
    try {
      await this.#store.put(font, bytes);
    } catch (e) {
      // Registered for this session, but not kept.
      this.#changed();
      throw new UserFontError("storage", name, e instanceof Error ? e.message : String(e));
    }
    this.#changed();
    return font;
  }

  /** Remove a font from the library and from the engine (its text goes back to a substitute). */
  async remove(engine: Pick<UserFontEngine, "execute">, name: string): Promise<void> {
    try {
      await this.#store.remove(name);
    } finally {
      try {
        await engine.execute("fonts.remove", { name });
      } catch {
        // The engine may have restarted without it: nothing to remove there.
      }
      this.#changed();
    }
  }

  /** Register every library font with the engine (when it starts or restarts). Returns how many. */
  async registerAll(engine: Pick<UserFontEngine, "registerFont">): Promise<number> {
    let n = 0;
    for (const f of await this.list()) {
      try {
        const bytes = await this.#store.get(f.name);
        if (bytes === null) continue;
        await engine.registerFont(f.name, bytes);
        n += 1;
      } catch {
        // A font the engine no longer accepts stays in the library; the manager shows it.
      }
    }
    return n;
  }
}

let shared: UserFontLibrary | null = null;

/** This browser's font library (one per page). */
export function userFontLibrary(): UserFontLibrary {
  shared ??= new UserFontLibrary();
  return shared;
}

/** Splits dropped or chosen files into font files and the rest (drawings). */
export function splitFontFiles<T extends { readonly name: string }>(
  files: readonly T[],
): { fonts: T[]; others: T[] } {
  const fonts: T[] = [];
  const others: T[] = [];
  for (const f of files) (isFontFileName(f.name) ? fonts : others).push(f);
  return { fonts, others };
}
