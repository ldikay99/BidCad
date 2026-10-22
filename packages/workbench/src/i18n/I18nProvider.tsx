import {
  type Catalogs,
  createI18n,
  type I18n,
  LANGUAGES,
  type LanguageCode,
  resolveLanguage,
} from "@bidcad/i18n";
import { loadCatalog } from "@bidcad/i18n/loaders";
import { createContext, type ReactNode, useContext, useEffect, useState } from "react";
import { useUi } from "../state/ui.ts";

const I18nContext = createContext<I18n>(createI18n({ locale: "en" }));

/** Translator for components: `const { t, tp } = useI18n()`. English works without a provider. */
export function useI18n(): I18n {
  return useContext(I18nContext);
}

/** The language in force: the stored choice, or the browser's preferred languages for `auto`. */
export function useLanguage(): LanguageCode {
  const preference = useUi((state) => state.language);
  return preference === "auto" ? resolveLanguage(navigator.languages) : preference;
}

/** Reading direction of a language, for the `dir` attribute of the scope element. */
export function useDirection(): "ltr" | "rtl" {
  const language = useLanguage();
  return LANGUAGES.find((entry) => entry.code === language)?.dir ?? "ltr";
}

/**
 * Provides the translator for the language in force. The document is never touched: `lang` and `dir`
 * belong to the scope element (see BidCadScope), so a host page keeps its own.
 */
export function I18nProvider({ children }: { children: ReactNode }) {
  const language = useLanguage();
  const [catalogs, setCatalogs] = useState<Catalogs>({});
  const loaded = catalogs[language] !== undefined;

  // Loads the catalog chunk on demand; English shows until it arrives.
  useEffect(() => {
    if (language === "en" || loaded) return;
    let cancelled = false;
    loadCatalog(language).then(
      (catalog) => {
        if (!cancelled && catalog !== undefined)
          setCatalogs((previous) => ({ ...previous, [language]: catalog }));
      },
      () => {
        // A failed chunk load keeps the English text.
      },
    );
    return () => {
      cancelled = true;
    };
  }, [language, loaded]);

  return <I18nContext value={createI18n({ locale: language, catalogs })}>{children}</I18nContext>;
}
