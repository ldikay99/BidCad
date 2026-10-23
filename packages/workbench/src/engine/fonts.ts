import {
  BUNDLED_FONTS,
  type EngineApi,
  FontLoader,
  type FontLoaderOptions,
  fontFamilies,
} from "@bidcad/engine-client";

/**
 * The browser fonts of one workbench: the bundled open fonts (served at `fonts/` next to the page
 * unless `options.baseUrl` says otherwise) are registered with its engine as its drawings need them
 * (the small Latin set at once). The engine redraws the open drawings after each registration.
 */
export function startFonts(engine: EngineApi, options: FontLoaderOptions = {}): FontLoader {
  const loader = new FontLoader(engine, options);
  loader.start();
  return loader;
}

/**
 * The font families the Text Style dialog offers: the bundled families first, then fonts registered
 * from elsewhere (local or uploaded fonts). Without an engine, the bundled families only.
 */
export async function availableFontFamilies(engine: EngineApi | null): Promise<string[]> {
  if (engine === null) return fontFamilies([], BUNDLED_FONTS);
  try {
    const r = await engine.fontList();
    return fontFamilies(r.value.registered, BUNDLED_FONTS);
  } catch {
    return fontFamilies([], BUNDLED_FONTS);
  }
}
