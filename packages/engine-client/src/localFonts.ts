// Fonts installed on this computer (Local Font Access API, where the browser offers it): the permission
// state, and mapping the font names a drawing uses to installed fonts, registered with the engine under
// those names. Loaded only when a drawing names a font no bundled file provides, or from the Fonts manager.
import { type FontEngine, fontNameKey, type LocalFont, localFontsAvailable } from "./fonts.ts";

/** Whether this page may read the installed fonts without asking (`unsupported` without the API). */
export async function localFontPermission(): Promise<"granted" | "prompt" | "denied" | "unsupported"> {
  if (!localFontsAvailable()) return "unsupported";
  const permissions = (globalThis.navigator as { permissions?: Permissions } | undefined)?.permissions;
  if (permissions === undefined) return "prompt";
  try {
    const status = await permissions.query({ name: "local-fonts" as PermissionName });
    return status.state === "granted" ? "granted" : status.state === "denied" ? "denied" : "prompt";
  } catch {
    return "prompt";
  }
}

/** A font name compared loosely: lower case, without the file extension, spaces, hyphens and underscores. */
export function looseFontName(name: string): string {
  return fontNameKey(name).replace(/[\s_-]+/g, "");
}

/** The installed font a drawing's font name means (by full, PostScript or family name), if any. */
export function matchLocalFont(name: string, fonts: readonly LocalFont[]): LocalFont | null {
  const want = looseFontName(name);
  if (want === "") return null;
  const regular = (f: LocalFont) => /^(regular|normal|book|roman)$/i.test(f.style.trim());
  return (
    fonts.find((f) => looseFontName(f.fullName) === want || looseFontName(f.postscriptName) === want) ??
    fonts.find((f) => looseFontName(f.family) === want && regular(f)) ??
    fonts.find((f) => looseFontName(f.family) === want) ??
    null
  );
}

/**
 * Register, for each drawing font name, the installed font it means, under that name too (so the
 * drawing finds it). Returns what each name was mapped to (its full name). Shape font names are skipped:
 * installed fonts are TrueType / OpenType.
 */
export async function mapLocalFonts(
  engine: Pick<FontEngine, "registerFont">,
  names: readonly string[],
  fonts: readonly LocalFont[],
): Promise<Map<string, string>> {
  const mapped = new Map<string, string>();
  for (const name of names) {
    if (name.trim().toLowerCase().endsWith(".shx")) continue;
    const font = matchLocalFont(name, fonts);
    if (font === null) continue;
    try {
      const bytes = await (await font.blob()).arrayBuffer();
      const regular = /^(regular|normal|book|roman)$/i.test(font.style.trim());
      const aliases = [name, font.postscriptName, ...(regular ? [font.family] : [])].filter(
        (a) => a.trim() !== "",
      );
      await engine.registerFont(font.fullName, bytes, { aliases: [...new Set(aliases)] });
      mapped.set(name, font.fullName);
    } catch {
      // This one keeps its substitute.
    }
  }
  return mapped;
}
