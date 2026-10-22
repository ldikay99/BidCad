export interface Language {
  /** BCP-47 code. */
  readonly code: string;
  /** Name of the language in that language (endonym). */
  readonly name: string;
  readonly dir: "ltr" | "rtl";
}

/** Languages shipped with the shell. More are added here and as `catalogs/<code>.json`. */
export const LANGUAGES = [
  { code: "en", name: "English", dir: "ltr" },
  { code: "es", name: "Español", dir: "ltr" },
] as const satisfies readonly Language[];

export type LanguageCode = (typeof LANGUAGES)[number]["code"];

export const DEFAULT_LANGUAGE: LanguageCode = "en";

export function isLanguageCode(value: unknown): value is LanguageCode {
  return LANGUAGES.some((language) => language.code === value);
}

/**
 * Resolves a list of preferred locales (for example `navigator.languages`) to a supported language by
 * primary subtag: `es-CO` becomes `es`, unknown languages become English.
 */
export function resolveLanguage(preferred: readonly string[]): LanguageCode {
  for (const tag of preferred) {
    const primary = tag.toLowerCase().split("-")[0];
    if (isLanguageCode(primary)) return primary;
  }
  return DEFAULT_LANGUAGE;
}
