/**
 * The locale tag the engine sets up the untouched first drawing for: the interface language, with the
 * region of the browser's locale when that locale is in the same language (`en` + `en-GB` → `en-GB`,
 * `es` + `es-MX` → `es-MX`); otherwise the language alone (a host that forces `es` on an English browser
 * gets a Spanish-speaking, metric setup, not the browser's region).
 */
export function startupLocale(language: string, browserLocale: string): string {
  const primary = (tag: string) => tag.split(/[-_]/, 1)[0]?.toLowerCase() ?? "";
  return browserLocale.length > 0 && primary(browserLocale) === primary(language) ? browserLocale : language;
}

/** The engine's first drawing is in inches (en-US); every other locale needs the startup setup. */
export function needsStartupSetup(locale: string): boolean {
  return !/^en([-_]US)?$/i.test(locale);
}
