import {
  BUNDLED_FONTS,
  chooseFont,
  type FontManifest,
  fontNameKey,
  isStrokeFont,
} from "@bidcad/engine-client";

/** How a font the drawing uses is used. */
export type FontUse = "font" | "bigFont" | "mtext";
/** What kind of font draws a text. */
export type FontKind = "builtin" | "truetype" | "shape";

/** One font the drawing names, as the `fonts` command reports it. */
export interface DrawingFont {
  readonly name: string;
  readonly use: FontUse;
  readonly styles: readonly string[];
  /** The font itself is available. */
  readonly found: boolean;
  readonly kind: FontKind;
  /** The font that draws the text (the name itself, or its substitute). */
  readonly drawnWith: string;
}

/** A font registered with the engine. */
export interface RegisteredFont {
  readonly name: string;
  readonly kind: "truetype" | "shape";
}

/** The answer of the `fonts` command. */
export interface FontsStatus {
  readonly stroke: string;
  readonly fontAlt: string;
  readonly registered: readonly RegisteredFont[];
  readonly drawing: readonly DrawingFont[];
  readonly missing: readonly string[];
}

const record = (v: unknown): Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : {};
const text = (v: unknown, fallback = ""): string => (typeof v === "string" ? v : fallback);
const list = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);

/** Reads the `fonts` command's answer (anything missing or malformed reads as empty). */
export function fontsFromEngine(value: unknown): FontsStatus {
  const v = record(value);
  const drawing: DrawingFont[] = [];
  for (const item of list(v.drawing)) {
    const d = record(item);
    const name = text(d.name).trim();
    if (name === "") continue;
    const use: FontUse = d.use === "bigFont" || d.use === "mtext" ? d.use : "font";
    const kind: FontKind = d.kind === "truetype" || d.kind === "shape" ? d.kind : "builtin";
    drawing.push({
      name,
      use,
      styles: list(d.styles).filter((s): s is string => typeof s === "string"),
      found: d.found === true,
      kind,
      drawnWith: text(d.drawnWith, text(v.stroke, "BidCad Stroke")),
    });
  }
  const registered: RegisteredFont[] = [];
  for (const item of list(v.registered)) {
    const r = record(item);
    const name = text(r.name);
    if (name !== "") registered.push({ name, kind: r.kind === "shape" ? "shape" : "truetype" });
  }
  return {
    stroke: text(v.stroke, "BidCad Stroke"),
    fontAlt: text(v.fontAlt),
    registered,
    drawing,
    missing: list(v.missing).filter((s): s is string => typeof s === "string"),
  };
}

/** The bundled family that stands in for a drawing font name, if one does. */
export function bundledFor(name: string, manifest: FontManifest = BUNDLED_FONTS): string | null {
  return chooseFont({ name, bold: false, italic: false }, manifest)?.family.family ?? null;
}

/** How a drawing font is drawn, for the manager's list. */
export type FontState =
  /** Drawn with itself: a user font, or the built-in font. */
  | { readonly state: "available" }
  /** Drawn with a bundled open font of the same metrics or look. */
  | { readonly state: "bundled"; readonly family: string }
  /** Not available: drawn with a substitute. */
  | { readonly state: "missing"; readonly substitute: string };

/**
 * The state of a drawing font: the engine's answer, except that names a bundled open font answers to are
 * shown as that font (they are registered under the drawing's name as soon as a drawing needs them).
 */
export function fontState(font: DrawingFont, manifest: FontManifest = BUNDLED_FONTS): FontState {
  const bundled = font.use === "bigFont" ? null : bundledFor(font.name, manifest);
  if (bundled !== null) return { state: "bundled", family: bundled };
  if (font.found) return { state: "available" };
  return { state: "missing", substitute: font.drawnWith };
}

/**
 * The fonts worth telling the person about when a drawing opens: those it names that nothing can draw
 * (no user font, no installed font, no bundled stand-in). Built-in stroke font names are drawn by the
 * stroke font on purpose, but a drawing that names a compiled shape font (`romans.shx`) loses its look,
 * so those are listed. Sorted, without duplicates (ignoring case).
 */
export function missingForNotice(status: FontsStatus, manifest: FontManifest = BUNDLED_FONTS): string[] {
  const out = new Map<string, string>();
  for (const f of status.drawing) {
    if (fontState(f, manifest).state !== "missing") continue;
    const key = f.name.toLowerCase();
    // A classic stroke font name without the `.shx` extension means the built-in font.
    if (!key.endsWith(".shx") && isStrokeFont(f.name, manifest)) continue;
    if (!out.has(key)) out.set(key, f.name);
  }
  return [...out.values()].sort((a, b) => (a.toLowerCase() < b.toLowerCase() ? -1 : 1));
}

/** The registered fonts that are neither bundled files nor the person's library fonts (installed fonts). */
export function otherRegistered(
  registered: readonly RegisteredFont[],
  userFonts: readonly { name: string }[],
  manifest: FontManifest = BUNDLED_FONTS,
): RegisteredFont[] {
  const user = new Set(userFonts.map((f) => fontNameKey(f.name)));
  return registered.filter((r) => {
    const key = fontNameKey(r.name);
    if (user.has(key)) return false;
    if (r.kind === "shape") return false;
    return (
      bundledFor(key, manifest) === null &&
      !manifest.families.some((f) => fontNameKey(f.regular.file) === key)
    );
  });
}

/** The file chooser's accepted types. */
export const FONT_FILE_ACCEPT = ".ttf,.otf,.ttc,.otc,.shx";

/** A size for people: bytes, KB or MB. */
export function sizeText(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
