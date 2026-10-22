import { format, type Params } from "./format.ts";
import type { MessageKey, PluralKey } from "./keys.gen.ts";
import { pluralFormIndex } from "./plural.ts";

export { format, type Params, placeholders } from "./format.ts";
export type { MessageKey, PluralKey } from "./keys.gen.ts";
export {
  DEFAULT_LANGUAGE,
  isLanguageCode,
  LANGUAGES,
  type Language,
  type LanguageCode,
  resolveLanguage,
} from "./languages.ts";
export { pluralCategories, pluralFormIndex } from "./plural.ts";

/** One language file (`catalogs/<code>.json`). An untranslated key is absent, never empty. */
export interface Catalog {
  readonly language: string;
  readonly messages: Readonly<Record<string, string>>;
  /** Plural forms keyed by the English `singular|plural` source. */
  readonly plurals?: Readonly<Record<string, readonly string[]>>;
}

export type Catalogs = Readonly<Record<string, Catalog | undefined>>;

export interface I18nOptions {
  locale: string;
  catalogs?: Catalogs;
}

export interface I18n<M extends string = MessageKey, P extends string = PluralKey> {
  readonly locale: string;
  /** Translates an English source string; falls back to the source itself. */
  t(source: M, params?: Params): string;
  /**
   * Translates a plural message. The source is the English forms joined with `|`
   * (`"{n} object|{n} objects"`); `{n}` is filled with the locale-formatted count.
   */
  tp(source: P, count: number, params?: Params): string;
}

function findCatalog(locale: string, catalogs: Catalogs | undefined): Catalog | undefined {
  if (catalogs === undefined) return undefined;
  return catalogs[locale] ?? catalogs[locale.split("-")[0] ?? locale];
}

/** Creates a translator for one locale. English needs no catalog: the key is the text. */
export function createI18n<M extends string = MessageKey, P extends string = PluralKey>(
  options: I18nOptions,
): I18n<M, P> {
  const { locale } = options;
  const catalog = findCatalog(locale, options.catalogs);
  let numberFormat: Intl.NumberFormat | undefined;
  return {
    locale,
    t(source, params) {
      const translated = catalog?.messages[source];
      return format(translated === undefined || translated === "" ? source : translated, params);
    },
    tp(source, count, params) {
      const forms = catalog?.plurals?.[source] ?? source.split("|");
      const index = pluralFormIndex(locale, count, forms.length);
      const template = forms[index] ?? forms[forms.length - 1] ?? source;
      numberFormat ??= new Intl.NumberFormat(locale);
      return format(template, { n: numberFormat.format(count), ...params });
    },
  };
}
