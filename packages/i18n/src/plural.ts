const CATEGORY_ORDER = ["zero", "one", "two", "few", "many", "other"] as const;

/** The plural categories of a locale in CLDR order, e.g. `["one", "other"]`. */
export function pluralCategories(locale: string): readonly string[] {
  const available = new Intl.PluralRules(locale).resolvedOptions().pluralCategories as readonly string[];
  return CATEGORY_ORDER.filter((category) => available.includes(category));
}

/**
 * Picks the index of the form to use for `count`.
 * A two-form list is the common case (singular, plural): `one` selects the first form, anything else
 * the second. Longer lists follow the CLDR category order of the locale.
 */
export function pluralFormIndex(locale: string, count: number, formCount: number): number {
  if (formCount <= 1) return 0;
  const category = new Intl.PluralRules(locale).select(count);
  if (formCount === 2) return category === "one" ? 0 : 1;
  const index = pluralCategories(locale).indexOf(category);
  return Math.min(Math.max(index, 0), formCount - 1);
}
