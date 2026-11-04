/** The region subtag (`GB` in `en-GB`, `419` in `es-419`) of a locale tag, or `""` when it has none. */
function regionOf(tag: string): string {
  const parts = tag.split(/[-_]/).slice(1);
  return parts.find((part) => /^([A-Za-z]{2}|\d{3})$/.test(part)) ?? "";
}

/**
 * The locale tag the engine sets up the untouched first drawing for. The interface opens in English
 * whatever the browser language, so the drawing's units follow the browser's region, not the interface
 * language: `en` + `en-GB` gives `en-GB` (metric), `en` + `es-ES` gives `en-ES` (metric), `en` + `en-US`
 * gives `en-US` (inches). A browser locale without a region gives the interface language alone (`en`,
 * inches). The tag only carries the region to the engine; no text is ever localized from it.
 */
export function startupLocale(language: string, browserLocale: string): string {
  const primary = (tag: string) => tag.split(/[-_]/, 1)[0]?.toLowerCase() ?? "";
  if (browserLocale.length === 0) return language;
  if (primary(browserLocale) === primary(language)) return browserLocale;
  const region = regionOf(browserLocale);
  return region === "" ? language : `${language}-${region}`;
}

/** The engine's first drawing is in inches (en-US); every other locale needs the startup setup. */
export function needsStartupSetup(locale: string): boolean {
  return !/^en([-_]US)?$/i.test(locale);
}
