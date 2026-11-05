// Fonts for the engine in the browser, which has no system fonts: a manifest of bundled open fonts
// (OFL-1.1 files served unmodified next to the app, `apps/web/public/fonts`) and a loader that
// registers the small Latin set when the engine starts and, whenever a drawing's text styles or
// MTEXT name a family or use a script no registered font provides (`fonts.needs`), fetches the
// matching file and registers it (`fonts.register`); the engine then redraws the open drawings.
//
// Drawing font names are mapped to metric-compatible open fonts (the classic sans, serif and mono
// families to Liberation Sans, Serif and Mono), to visually close ones (narrow and humanist sans
// names to Noto Sans), and single-stroke drafting font names to the built-in stroke font.
import type { FontList, FontNeed, FontNeeds, Hello, StateDelta, TextScript } from "@bidcad/protocol";
import type { RecoveredEvent, RegisterFontOptions } from "./client.ts";
import type { UserFontLibrary } from "./userFonts.ts";

/** A writing system a font covers (`latin` is not reported by `fonts.needs`: the Latin set is always registered). */
export type FontScript = "latin" | TextScript;

/** One face of a bundled family: its file (under the fonts base URL) and size in bytes. */
export interface FontFace {
  file: string;
  size: number;
  /** Further names drawings use for exactly this face (file stems such as `arialbd`). */
  aliases?: readonly string[];
}

export interface FontFamily {
  /** The family as its files name it ("Liberation Sans"). */
  family: string;
  /**
   * Names drawings use for the family (lower case, no extension): metric-compatible originals
   * first. A face is registered under each of them (with ` bold`, ` italic`… for the other faces).
   */
  aliases: readonly string[];
  regular: FontFace;
  bold?: FontFace;
  italic?: FontFace;
  boldItalic?: FontFace;
  scripts: readonly FontScript[];
  /** The regular face is registered when the engine starts. */
  startup?: boolean;
  /** The face of these scripts' text when no registered font has their characters. */
  fallbackFor?: readonly TextScript[];
  /** Metric-compatible with the aliases' originals (same advance widths): text keeps its length. */
  metricCompatible?: boolean;
}

export interface FontManifest {
  families: readonly FontFamily[];
  /** Font names drawn with the built-in stroke font: never fetched (lower case, no extension). */
  stroke: readonly string[];
}

/** The fonts bundled under `apps/web/public/fonts` (sizes are checked by a test against the files). */
export const BUNDLED_FONTS: FontManifest = {
  families: [
    {
      family: "Liberation Sans",
      aliases: [
        "liberation sans",
        "liberationsans",
        "arial",
        "arimo",
        "helvetica",
        "helv",
        "swiss",
        "arial unicode ms",
        "nimbus sans",
        "nimbus sans l",
        "sans-serif",
      ],
      regular: { file: "LiberationSans-Regular.ttf", size: 410_712 },
      bold: {
        file: "LiberationSans-Bold.ttf",
        size: 414_456,
        aliases: ["arialbd", "arial-boldmt", "helvetica-bold"],
      },
      italic: {
        file: "LiberationSans-Italic.ttf",
        size: 415_816,
        aliases: ["ariali", "arial-italicmt", "helvetica-oblique"],
      },
      boldItalic: {
        file: "LiberationSans-BoldItalic.ttf",
        size: 408_996,
        aliases: ["arialbi", "arial-bolditalicmt", "helvetica-boldoblique"],
      },
      scripts: ["latin", "greek", "cyrillic", "hebrew"],
      startup: true,
      fallbackFor: ["greek", "cyrillic"],
      metricCompatible: true,
    },
    {
      family: "Liberation Serif",
      aliases: [
        "liberation serif",
        "liberationserif",
        "times new roman",
        "timesnewroman",
        "times new roman ps",
        "times",
        "tinos",
        "tms rmn",
        "nimbus roman",
        "serif",
      ],
      regular: { file: "LiberationSerif-Regular.ttf", size: 393_576 },
      bold: {
        file: "LiberationSerif-Bold.ttf",
        size: 370_096,
        aliases: ["timesbd", "timesnewromanps-boldmt", "times-bold"],
      },
      italic: {
        file: "LiberationSerif-Italic.ttf",
        size: 375_632,
        aliases: ["timesi", "timesnewromanps-italicmt", "times-italic"],
      },
      boldItalic: {
        file: "LiberationSerif-BoldItalic.ttf",
        size: 376_772,
        aliases: ["timesbi", "timesnewromanps-bolditalicmt", "times-bolditalic"],
      },
      scripts: ["latin", "greek", "cyrillic", "hebrew"],
      startup: true,
      metricCompatible: true,
    },
    {
      family: "Liberation Mono",
      aliases: [
        "liberation mono",
        "liberationmono",
        "courier new",
        "couriernew",
        "courier",
        "cour",
        "cousine",
        "nimbus mono",
        "monospace",
      ],
      regular: { file: "LiberationMono-Regular.ttf", size: 319_508 },
      bold: {
        file: "LiberationMono-Bold.ttf",
        size: 307_996,
        aliases: ["courbd", "couriernewps-boldmt", "courier-bold"],
      },
      italic: {
        file: "LiberationMono-Italic.ttf",
        size: 281_536,
        aliases: ["couri", "couriernewps-italicmt", "courier-oblique"],
      },
      boldItalic: {
        file: "LiberationMono-BoldItalic.ttf",
        size: 284_068,
        aliases: ["courbi", "couriernewps-bolditalicmt", "courier-boldoblique"],
      },
      scripts: ["latin", "greek", "cyrillic", "hebrew"],
      startup: true,
      metricCompatible: true,
    },
    {
      family: "Noto Sans",
      aliases: [
        "noto sans",
        "notosans",
        "verdana",
        "tahoma",
        "segoe ui",
        "calibri",
        "dejavu sans",
        "open sans",
      ],
      regular: { file: "NotoSans-Regular.ttf", size: 431_364 },
      scripts: ["latin", "greek", "cyrillic"],
    },
    {
      family: "Noto Sans Condensed",
      aliases: [
        "noto sans condensed",
        "arial narrow",
        "arialnarrow",
        "arialn",
        "helvetica narrow",
        "helvetica condensed",
        "swiss narrow",
      ],
      regular: { file: "NotoSans-Condensed.ttf", size: 427_136 },
      scripts: ["latin", "greek", "cyrillic"],
    },
    {
      family: "Noto Sans Arabic",
      aliases: [
        "noto sans arabic",
        "notosansarabic",
        "arabic typesetting",
        "simplified arabic",
        "traditional arabic",
      ],
      regular: { file: "NotoSansArabic-Regular.ttf", size: 142_140 },
      scripts: ["arabic"],
      fallbackFor: ["arabic"],
    },
    {
      family: "Noto Sans Hebrew",
      aliases: ["noto sans hebrew", "notosanshebrew", "david", "miriam"],
      regular: { file: "NotoSansHebrew-Regular.ttf", size: 16_836 },
      scripts: ["hebrew"],
      fallbackFor: ["hebrew"],
    },
    {
      family: "Noto Sans SC",
      aliases: [
        "noto sans sc",
        "notosanssc",
        "simsun",
        "nsimsun",
        "simhei",
        "microsoft yahei",
        "msyh",
        "songti sc",
        "heiti sc",
      ],
      regular: { file: "NotoSansSC-Regular.otf", size: 8_331_336 },
      scripts: ["han"],
      fallbackFor: ["han"],
    },
    {
      family: "Noto Sans JP",
      aliases: [
        "noto sans jp",
        "notosansjp",
        "ms gothic",
        "msgothic",
        "ms pgothic",
        "ms mincho",
        "meiryo",
        "yu gothic",
        "hiragino sans",
      ],
      regular: { file: "NotoSansJP-Regular.otf", size: 4_533_028 },
      scripts: ["han", "kana"],
      fallbackFor: ["kana"],
    },
    {
      family: "Noto Sans KR",
      aliases: [
        "noto sans kr",
        "notosanskr",
        "malgun gothic",
        "malgun",
        "gulim",
        "dotum",
        "batang",
        "apple sd gothic neo",
      ],
      regular: { file: "NotoSansKR-Regular.otf", size: 4_644_748 },
      scripts: ["han", "hangul"],
      fallbackFor: ["hangul"],
    },
  ],
  stroke: [
    "txt",
    "simplex",
    "romans",
    "romand",
    "romanc",
    "romant",
    "complex",
    "italic",
    "italicc",
    "italict",
    "monotxt",
    "isocp",
    "isocp2",
    "isocp3",
    "isoct",
    "isoct2",
    "isoct3",
    "isocpeur",
    "isocteur",
    "scripts",
    "scriptc",
    "greeks",
    "greekc",
    "gothice",
    "gothicg",
    "gothici",
    "syastro",
    "symap",
    "symath",
    "symeteo",
    "symusic",
    "bidcad stroke",
  ],
};

export type FaceKind = "regular" | "bold" | "italic" | "boldItalic";

const FACE_SUFFIX: Record<FaceKind, readonly string[]> = {
  regular: [""],
  bold: [" bold", "-bold"],
  italic: [" italic", "-italic"],
  boldItalic: [" bold italic", "-bolditalic"],
};

/** Most aliases one registration carries (the engine accepts 64). */
const MAX_ALIASES = 64;

/** A font name as the engine's registry keys it: lower case, trimmed, without the file extension. */
export function fontNameKey(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/\.(ttf|otf|ttc|otc|shx)$/, "");
}

/** Whether a drawing font name means the built-in stroke font (`.shx` files and classic stroke names). */
export function isStrokeFont(name: string, manifest: FontManifest = BUNDLED_FONTS): boolean {
  const raw = name.trim().toLowerCase();
  return raw === "" || raw.endsWith(".shx") || manifest.stroke.includes(fontNameKey(raw));
}

function faceOf(f: FontFamily, kind: FaceKind): FontFace | undefined {
  return kind === "regular" ? f.regular : f[kind];
}

/** One file to register: its family, face and the names it answers to. */
export interface FontChoice {
  family: FontFamily;
  face: FaceKind;
  file: string;
  /** The names to register besides the file's own (aliases with the face's suffix, face aliases). */
  aliases: string[];
}

/** The names a face of `family` is registered under (besides its file name). */
export function faceAliases(family: FontFamily, kind: FaceKind): string[] {
  const out: string[] = [];
  const add = (n: string) => {
    const k = fontNameKey(n);
    if (k !== "" && !out.includes(k) && out.length < MAX_ALIASES) out.push(k);
  };
  for (const a of faceOf(family, kind)?.aliases ?? []) add(a);
  for (const suffix of FACE_SUFFIX[kind]) {
    add(`${family.family}${suffix}`);
    for (const a of family.aliases) add(`${a}${suffix}`);
  }
  return out;
}

function choice(family: FontFamily, kind: FaceKind): FontChoice | null {
  const face = faceOf(family, kind) ?? (kind === "regular" ? undefined : family.regular);
  if (!face) return null;
  const real: FaceKind = faceOf(family, kind) ? kind : "regular";
  return { family, face: real, file: face.file, aliases: faceAliases(family, real) };
}

/**
 * The bundled file for a font name a drawing uses (with the weight MTEXT asks for), or `null` when
 * none fits (or it is a stroke font). A face alias (`arialbd`) picks its face; a family alias picks
 * the face the weight asks for.
 */
export function chooseFont(need: FontNeed, manifest: FontManifest = BUNDLED_FONTS): FontChoice | null {
  if (isStrokeFont(need.name, manifest)) return null;
  const key = fontNameKey(need.name);
  const kinds: FaceKind[] = ["regular", "bold", "italic", "boldItalic"];
  for (const family of manifest.families) {
    for (const kind of kinds) {
      const face = faceOf(family, kind);
      if (face && (fontNameKey(face.file) === key || face.aliases?.includes(key)))
        return choice(family, kind);
    }
  }
  const wanted: FaceKind = need.bold
    ? need.italic
      ? "boldItalic"
      : "bold"
    : need.italic
      ? "italic"
      : "regular";
  for (const family of manifest.families) {
    if (family.aliases.includes(key) || fontNameKey(family.family) === key) return choice(family, wanted);
    // A family name with its face spelled out ("Arial Bold", "times new roman-italic").
    for (const kind of kinds) {
      if (kind === "regular") continue;
      const named = FACE_SUFFIX[kind].some((s) =>
        [family.family, ...family.aliases].some((a) => fontNameKey(`${a}${s}`) === key),
      );
      if (named) return choice(family, kind);
    }
  }
  return null;
}

/** The bundled file that covers `script` when no registered font does. */
export function fallbackFont(script: TextScript, manifest: FontManifest = BUNDLED_FONTS): FontChoice | null {
  const family =
    manifest.families.find((f) => f.fallbackFor?.includes(script)) ??
    manifest.families.find((f) => f.scripts.includes(script));
  return family ? choice(family, "regular") : null;
}

/** The families the Text Style dialog offers: the bundled ones, then fonts registered from elsewhere. */
export function fontFamilies(
  registered: readonly string[] = [],
  manifest: FontManifest = BUNDLED_FONTS,
): string[] {
  const known = new Set<string>();
  for (const f of manifest.families) {
    known.add(fontNameKey(f.family));
    for (const a of f.aliases) known.add(a);
    for (const kind of ["regular", "bold", "italic", "boldItalic"] as const) {
      const face = faceOf(f, kind);
      if (!face) continue;
      known.add(fontNameKey(face.file));
      for (const a of faceAliases(f, kind)) known.add(a);
    }
  }
  const extra = registered.filter((r) => !known.has(fontNameKey(r)));
  return [...manifest.families.map((f) => f.family), ...extra];
}

/** What the loader needs from the engine (an `EngineClient`, or a fake in tests). */
export interface FontEngine {
  readonly ready: Promise<Hello>;
  onDelta(l: (d: StateDelta) => void): () => void;
  onRecovered(l: (e: RecoveredEvent) => void): () => void;
  fontList(): Promise<{ value: FontList }>;
  fontNeeds(): Promise<{ value: FontNeeds }>;
  registerFont(name: string, bytes: ArrayBuffer, options?: RegisterFontOptions): Promise<unknown>;
}

export interface FontLoaderOptions {
  /** Where the font files are served (default: `fonts/` next to the page). */
  baseUrl?: string | URL;
  manifest?: FontManifest;
  /** Fetches a font file (default: `fetch`). */
  fetch?: (url: string) => Promise<Response>;
  /** Wait this long after a drawing changed before asking what it needs (ms, default 250). */
  debounceMs?: number;
  /** A file could not be fetched or registered (the text keeps the stroke font). */
  onError?: (file: string, error: unknown) => void;
  /**
   * The person's own fonts, registered when the engine starts (default: this browser's library;
   * `null`: none).
   */
  userFonts?: UserFontLibrary | null;
  /**
   * Fonts installed on this computer (Local Font Access API): with `"auto"` (the default) a font a
   * drawing names that no bundled file provides is taken from the installed fonts when the person
   * has already allowed the access; the permission is never asked for here. `"off"` never looks.
   */
  localFonts?: "auto" | "off";
}

function defaultBase(): string {
  try {
    return new URL("fonts/", globalThis.document?.baseURI ?? globalThis.location?.href).href;
  } catch {
    return "/fonts/";
  }
}

/**
 * Registers the bundled fonts the open drawings need. `start()` registers the startup set once the
 * engine is up and then follows the drawings; after a crash it checks again what the restored engine
 * has (the journal restores registered fonts; without one they are registered again).
 */
export class FontLoader {
  readonly manifest: FontManifest;
  readonly #engine: FontEngine;
  readonly #base: string;
  readonly #fetch: (url: string) => Promise<Response>;
  readonly #debounce: number;
  readonly #onError: ((file: string, error: unknown) => void) | undefined;
  /** Files registered in the current engine (by file name). */
  readonly #registered = new Set<string>();
  /** Files that failed (not tried again until the engine restarts). */
  readonly #failed = new Set<string>();
  /** Drawing uids seen (a new one means a drawing was opened). */
  readonly #uids = new Set<string>();
  #unsubscribe: Array<() => void> = [];
  #running: Promise<void> | null = null;
  #again = false;
  /** The startup set must be (re)registered on the next run. */
  #startupDue = false;
  #timer: ReturnType<typeof setTimeout> | null = null;
  /** Callers waiting for the scheduled run. */
  #waiters: Array<() => void> = [];
  #stopped = false;
  #generation = 0;
  readonly #userFonts: UserFontLibrary | null | undefined;
  readonly #localMode: "auto" | "off";
  /** Drawing font names already looked up among the installed fonts (by key). */
  readonly #localTried = new Set<string>();

  constructor(engine: FontEngine, options: FontLoaderOptions = {}) {
    this.#engine = engine;
    this.manifest = options.manifest ?? BUNDLED_FONTS;
    this.#base = String(options.baseUrl ?? defaultBase());
    this.#fetch = options.fetch ?? ((url) => fetch(url));
    this.#debounce = options.debounceMs ?? 250;
    this.#onError = options.onError;
    this.#userFonts = options.userFonts;
    this.#localMode = options.localFonts ?? "auto";
  }

  /** The files registered so far in the current engine. */
  get registered(): ReadonlySet<string> {
    return this.#registered;
  }

  /** The families the Text Style dialog can offer (see `fontFamilies`). */
  families(registered: readonly string[] = []): string[] {
    return fontFamilies(registered, this.manifest);
  }

  /** The URL a manifest file is fetched from. */
  url(file: string): string {
    return new URL(file, this.#base).href;
  }

  start(): void {
    this.#stopped = false;
    this.#unsubscribe = [
      this.#engine.onDelta((d) => this.#onDelta(d)),
      this.#engine.onRecovered(() => {
        this.#generation += 1;
        this.#registered.clear();
        this.#failed.clear();
        this.#localTried.clear();
        this.#startupDue = true;
        void this.#schedule(0);
      }),
    ];
    this.#startupDue = true;
    void this.#schedule(0);
  }

  stop(): void {
    this.#stopped = true;
    for (const u of this.#unsubscribe.splice(0)) u();
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
    for (const w of this.#waiters.splice(0)) w();
  }

  /** Resolves when nothing is scheduled or running (tests, and before a screenshot). */
  async idle(): Promise<void> {
    while (this.#timer !== null || this.#running !== null) {
      if (this.#timer !== null) await new Promise<void>((r) => this.#waiters.push(r));
      const running = this.#running;
      if (running) await running;
    }
  }

  /** Ask now what the drawings need and register it. */
  check(): Promise<void> {
    return this.#schedule(0);
  }

  #onDelta(d: StateDelta): void {
    let changed = d.tablesChanged?.styles === true || d.committed.length > 0;
    for (const doc of d.docs ?? []) {
      if (!this.#uids.has(doc.uid)) {
        this.#uids.add(doc.uid);
        changed = true;
      }
    }
    if (changed) void this.#schedule(this.#debounce);
  }

  /** Run after `delay` ms (a later call restarts the wait); resolves once that run is over. */
  #schedule(delay: number): Promise<void> {
    if (this.#stopped) return Promise.resolve();
    return new Promise<void>((resolve) => {
      this.#waiters.push(resolve);
      if (this.#timer) clearTimeout(this.#timer);
      this.#timer = setTimeout(() => {
        this.#timer = null;
        const waiting = this.#waiters.splice(0);
        void this.#run().finally(() => {
          for (const w of waiting) w();
        });
      }, delay);
    });
  }

  async #run(): Promise<void> {
    if (this.#running) {
      this.#again = true;
      return this.#running;
    }
    const work = (async () => {
      try {
        await this.#engine.ready;
        do {
          this.#again = false;
          if (this.#startupDue) {
            this.#startupDue = false;
            await this.#startup();
          }
          await this.#satisfy();
        } while (this.#again && !this.#stopped);
      } catch {
        // The engine stopped or crashed: the next start or recovery tries again.
      }
    })();
    this.#running = work;
    try {
      await work;
    } finally {
      this.#running = null;
    }
  }

  /** Register the startup set (what the engine already has is kept), then the person's own fonts. */
  async #startup(): Promise<void> {
    const have = new Set((await this.#engine.fontList()).value.registered);
    for (const family of this.manifest.families) {
      if (!family.startup) continue;
      const c = choice(family, "regular");
      if (!c) continue;
      if (have.has(fontNameKey(c.file))) this.#registered.add(c.file);
      else await this.#register(c);
    }
    if (this.#userFonts !== null && !this.#stopped) {
      try {
        // The library code loads only here (the default library is this browser's).
        const library = this.#userFonts ?? (await import("./userFonts.ts")).userFontLibrary();
        await library.registerAll(this.#engine);
      } catch {
        // The library could not be read: the drawings keep their substitutes.
      }
    }
  }

  /** Register what `fonts.needs` reports and a bundled file provides. */
  async #satisfy(): Promise<void> {
    const needs = (await this.#engine.fontNeeds()).value;
    const choices: FontChoice[] = [];
    for (const n of needs.families) {
      const c = chooseFont(n, this.manifest);
      if (c) choices.push(c);
    }
    for (const s of needs.scripts) {
      const c = fallbackFont(s, this.manifest);
      if (c) choices.push(c);
    }
    for (const c of choices) {
      if (this.#stopped) return;
      if (!this.#registered.has(c.file) && !this.#failed.has(c.file)) await this.#register(c);
    }
    // Names no bundled file provides: an installed font of that name, when the person allows it.
    const local = needs.families
      .filter((n) => chooseFont(n, this.manifest) === null && !isStrokeFont(n.name, this.manifest))
      .map((n) => n.name)
      .filter((n) => !this.#localTried.has(fontNameKey(n)));
    if (local.length > 0 && this.#localMode === "auto" && localFontsAvailable() && !this.#stopped) {
      for (const n of local) this.#localTried.add(fontNameKey(n));
      try {
        const { localFontPermission, mapLocalFonts } = await import("./localFonts.ts");
        if ((await localFontPermission()) === "granted") {
          await mapLocalFonts(this.#engine, local, await queryLocalFonts());
        }
      } catch {
        // An installed font that fails to register keeps its substitute.
      }
    }
  }

  async #register(c: FontChoice): Promise<void> {
    const generation = this.#generation;
    const url = this.url(c.file);
    try {
      const r = await this.#fetch(url);
      if (!r.ok) throw new Error(`${r.status} ${r.statusText}`);
      const bytes = await r.arrayBuffer();
      if (this.#stopped || generation !== this.#generation) return;
      await this.#engine.registerFont(c.file, bytes, { aliases: c.aliases, url });
      this.#registered.add(c.file);
    } catch (e) {
      if (generation !== this.#generation) return;
      this.#failed.add(c.file);
      this.#onError?.(c.file, e);
    }
  }
}

/** A font the browser offers through the Local Font Access API. */
export interface LocalFont {
  family: string;
  fullName: string;
  postscriptName: string;
  style: string;
  blob(): Promise<Blob>;
}

/** Whether this browser offers the Local Font Access API (`queryLocalFonts`). */
export function localFontsAvailable(): boolean {
  return typeof (globalThis as { queryLocalFonts?: unknown }).queryLocalFonts === "function";
}

/**
 * The fonts installed on this computer (Local Font Access API). Call it from a user gesture (a click):
 * the browser asks the person for permission. Empty when the API is missing or permission is refused.
 */
export async function queryLocalFonts(): Promise<LocalFont[]> {
  const query = (globalThis as { queryLocalFonts?: () => Promise<LocalFont[]> }).queryLocalFonts;
  if (typeof query !== "function") return [];
  try {
    return await query.call(globalThis);
  } catch {
    return [];
  }
}

/**
 * Register a local font chosen by the person, under its full name and, for a regular face, its family
 * name and PostScript name, so drawings naming it find it. Its bytes are kept by the journal (it can't
 * be fetched again from a URL).
 */
export async function registerLocalFont(
  engine: Pick<FontEngine, "registerFont">,
  font: LocalFont,
): Promise<void> {
  const bytes = await (await font.blob()).arrayBuffer();
  const regular = /^(regular|normal|book|roman)$/i.test(font.style.trim());
  const aliases = [
    font.postscriptName,
    ...(regular ? [font.family] : [`${font.family} ${font.style}`]),
  ].filter((a) => a.trim() !== "");
  await engine.registerFont(font.fullName, bytes, { aliases });
}
