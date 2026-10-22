import type { Catalog } from "./index.ts";
import type { LanguageCode } from "./languages.ts";

/**
 * Lazy catalog loaders, one chunk per language. English needs no catalog: the key is the text.
 * Adding a language adds one line here (plus its row in languages.ts).
 */
const loaders: Record<Exclude<LanguageCode, "en">, () => Promise<Catalog>> = {
  es: async () => (await import("../catalogs/es.json")).default,
};

export async function loadCatalog(language: LanguageCode): Promise<Catalog | undefined> {
  if (language === "en") return undefined;
  return await loaders[language]();
}
