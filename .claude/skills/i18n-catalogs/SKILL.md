---
name: i18n-catalogs
description: Use when adding or changing any user-visible string in BidCad, working on packages/i18n (the own typed catalog module), adding a language, migrating the 15 TSV catalogs from the source repository to JSON, or running/fixing the missing/unused-key CI checks.
---

# BidCad i18n catalogs

Authoritative source: `plan.md` §3.3 (i18n row), §5.5, §6 P4.11 and P6.6. `REGLAS.md` overrides. All text English. Owner agent: `i18n-engineer` (haiku) for translation/migration work; `frontend-engineer` for the module code.

## 1. Principles

1. **Own module, no i18n library** (no i18next, FormatJS, Lingui). Package `packages/i18n`, consumed by `apps/web/src/i18n`.
2. **Keys are the English source text.** `t("Apply")` looks up `"Apply"`; English needs no catalog and falls back to the key itself. Missing translation → the English key is shown (never an empty string, never the language code).
3. **Typed**: the set of known keys is generated from the source (`keys.gen.ts`), so `t("Aply")` is a compile error; `t(variable)` is forbidden.
4. **Launch language: English only (REGLAS R-43).** Spanish and the other languages are optional and integrated later; no check fails on an incomplete non-English catalog and no task adds non-English rows unless the owner asks. The other 14 migrate in Phase 6 (P6.6) from the source repository, then new ones can be added.
5. **Never translated:** command ids, aliases and keywords typed at the command line, system-variable names, DXF group codes, file extensions, layer/block/style names, any text stored in the drawing (MTEXT, attributes, dimension overrides, table cells), user names, technology names. UI chrome around them is translated.
6. Display-time only: translation never changes data, engine input or automation output (JSON API/MCP always English ids/messages).

## 2. Package layout

```
packages/i18n/
  src/
    index.ts            # createI18n, I18nProvider-agnostic core, types
    core.ts             # lookup, format, plural
    plural.ts           # Intl.PluralRules wrapper + form-count validation
    keys.gen.ts         # GENERATED union type of all source keys (do not edit)
    languages.ts        # LANGUAGES table: code, native name, dir, plural forms
  catalogs/
    es.json  pt-BR.json  de.json  fr.json  it.json  cs.json  ru.json  uk.json
    el.json  hu.json  sv.json  tr.json  ar.json  ko.json  zh.json     # after P6.6
  scripts/
    extract.ts          # scans apps/web + packages/*, writes keys.gen.ts + source.json
    check.ts            # CI: missing / unused / placeholder / plural checks
    migrate-tsv.ts      # one-shot source TSV -> JSON converter (see section 7)
  test/
packages/workbench/src/i18n/  # provider.tsx, useT.ts, locale detection, language picker data
```
`en` has no file: its catalog is derived (`source.json` = extracted keys, used by the checks and the translator tooling).

## 3. Catalog format (JSON)

One file per language, flat object, keys sorted (stable diffs). Contexts are separate top-level sections, not key prefixes:

```json
{
  "$schema": "./catalog.schema.json",
  "language": "es",
  "messages": {
    "Apply": "Aplicar",
    "Layer {name} is locked": "La capa {name} está bloqueada",
    "Changed: {n}": "Modificados: {n}"
  },
  "menu": {
    "Dimension": "Acotar"
  },
  "plurals": {
    "{n} object selected": ["{n} objeto seleccionado", "{n} objetos seleccionados"]
  }
}
```
- `messages`: ordinary labels (the source's empty context).
- `menu`: menu-bar headings that may differ from command/object labels (the source's `menu` context); lookup falls back to `messages` then to the key.
- `plurals`: arrays with exactly as many forms as the language's `Intl.PluralRules` categories require, in CLDR order. Spanish/English/German: `["one","other"]`; Czech `one,few,other`; Russian/Ukrainian `one,few,many,other`; Arabic `zero,one,two,few,many,other`; Korean/Chinese/Hungarian/Turkish handled per CLDR (Korean/Chinese: `["other"]`; Hungarian/Turkish `one,other` per CLDR — the source used one form, the migration normalises to CLDR).
- `languages.ts` records `pluralCategories` per language (computed once from `new Intl.PluralRules(code).resolvedOptions().pluralCategories` and asserted by tests, so the file and the platform agree).
- Values are never empty; an untranslated key is **absent**, not `""`.
- `ar` is right-to-left: `dir: "rtl"`, set `document.documentElement.dir`; use logical CSS properties (`ms-*`, `ps-*`, `start`/`end`) everywhere in the UI so RTL works.

### Placeholders
- Named, ICU-like: `{name}`, `{n}`, `{color}`. Identifiers `[a-zA-Z_][a-zA-Z0-9_]*`. A translation may reorder placeholders but must contain **exactly the same set** as the source.
- Inserted values are never re-scanned (a user value containing `{n}` stays literal). Unknown placeholder at runtime → left as written.
- Literal braces: `{{` and `}}`.
- No HTML/markup in strings. If inline emphasis/links are needed use a rich-text function: `t.rich("See {link}", { link: <a …>…</a> })` where the translated string contains only the placeholder.
- Numbers/dates are formatted by the caller with `Intl.*` and passed in as strings; drawing coordinates are formatted by the engine.

## 4. Runtime API

```ts
// packages/i18n/src/core.ts
export type Params = Readonly<Record<string, string | number>>;

export interface Translator {
  (key: MessageKey, params?: Params): string;           // t("Layer {name} is locked", { name })
  plural(key: PluralKey, n: number, params?: Params): string; // {n} injected automatically
  menu(key: MenuKey): string;
  readonly locale: string;
}

export function createTranslator(catalog: Catalog | null, locale: string): Translator {
  const rules = new Intl.PluralRules(locale);
  const t = ((key, params) => format(catalog?.messages[key] ?? key, params)) as Translator;
  t.plural = (key, n, params) => {
    const forms = catalog?.plurals[key];
    const index = forms ? Math.min(pluralIndex(rules.select(n), locale), forms.length - 1) : n === 1 ? 0 : 1;
    const text = forms?.[index] ?? englishPlural(key, n);
    return format(text, { n: new Intl.NumberFormat(locale).format(n), ...params });
  };
  t.menu = (key) => catalog?.menu?.[key] ?? catalog?.messages[key] ?? key;
  return t;
}
```
Rules:
- English plural source is stored as `"{n} object selected"` / the key of the singular form with the plural form derived in `source.json` as `"{n} object selected|{n} objects selected"`; the extractor takes both forms from `t.plural("{n} object selected|{n} objects selected", n)`. (Key = the `|`-joined English forms.)
- `format` is a single linear scan, no regex backtracking, O(n); bounded input length.
- React: `useT()` returns the translator memoised per locale (React Compiler handles memoisation); the provider holds the active language in `state/ui.ts` (`"auto" | LanguageCode`). `auto` resolves from `navigator.languages` by primary subtag (`es-CO` → `es`, `pt-BR` → `pt-BR`, unknown → `en`).
- Catalogs load lazily with dynamic `import()` per language (one chunk each, ≤ 80 KB gz); `en` is instant; switching language re-renders via store, no page reload. While loading, English shows.
- Persist the choice (try/catch around storage). Set `<html lang dir>`.
- Outside React (stores, engine-client error mapping) use `getTranslator()`; never cache translated strings in state — cache keys + params and translate at render.

## 5. Writing strings (rules for every UI author)

- Full sentences as one key; never assemble sentences from fragments or by concatenation; never `t("a") + " " + t("b")`.
- Use placeholders for variables, even if the English reads fine without; translators need reordering.
- Keep keys short and stable; changing English wording changes the key and orphans all translations — avoid cosmetic rewrites, do them deliberately with the migration tool (`pnpm --filter i18n rekey "old" "new"` updates every catalog).
- Same English word, different meaning ("Open" verb vs state, "Block", "Plot", "Layout") → use a context section (`menu`) or disambiguate the English source ("Open (state)"), never rely on translators guessing.
- Never put punctuation/ellipsis variance into code: `"Save As…"` is the key (single U+2026 character).
- Accelerators/mnemonics are separate metadata in the layout JSON, not `&` in strings.
- Error messages shown from the engine arrive as English text in `StateDelta.errors`; the UI maps known engine message ids to keys if present (`error.id`), otherwise shows English as is. The engine log/prompt text is **not** translated in v1 (command line stays English like the source's behaviour); only chrome is.
- Do not translate aria-labels differently from visible text unless needed; aria strings are also `t()` keys and are extracted.
- No product/vendor/company names in any string: see section 7 (removal) and `cargo xtask branding`.

## 6. CI checks (`packages/i18n/scripts/check.ts`, run by `pnpm -r test` and available as `scripts/test-scope.sh ts i18n`)

1. **Extract**: parse all `.ts/.tsx` under `packages/*/src` and `apps/web/src` with the TypeScript compiler API; collect literal first arguments of `t(...)`, `t.plural(...)`, `t.menu(...)`, `t.rich(...)`. **Error** if the first argument is not a string literal (dynamic keys forbidden) and if `t(` is called through an alias the extractor cannot see.
2. **Missing keys**: every key used in code must exist in `source.json` (generated; stale `keys.gen.ts` = failure, regenerate with `pnpm --filter i18n extract`). For **es** (launch language) every key must also be translated → failure. For other migrated languages missing keys are a **warning** with a coverage percentage (fail below a threshold set in `languages.ts`, default 90 %).
3. **Unused keys**: a key present in a catalog but not in `source.json` → failure (dead translation); remove it. A key in `source.json` not found in code can only happen with stale extraction.
4. **Placeholder parity**: set of `{name}` placeholders in translation = set in source; plural arrays: every form contains `{n}`.
5. **Plural form count** equals the language's CLDR categories.
6. **Format**: valid JSON against `catalog.schema.json`, keys sorted, no empty values, no leading/trailing whitespace unless source has it (source keys have none; the migration trims — see §7), no duplicate keys (JSON parse with a duplicate-key detector), UTF-8 NFC.
7. **Branding**: no value (or key) matches the forbidden-name list used by `cargo xtask branding` (the list is shared in `xtask/branding.txt`).
8. **Never-translate guard**: every word in the source that matches a registered command id/alias (from the registry snapshot fixture) and appears inside double quotes in the source must stay identical in the translation; tokens listed in `never-translate.json` (sysvar names, keywords) must survive unchanged.
9. **Round trip**: for every language, `format(translated, sampleParams)` runs without throwing and contains no `undefined`.

A failing check prints `catalogs/es.json: missing "Apply"` style lines (file, kind, key). Fix by adding the translation (es), removing the dead key, or aligning placeholders. Never silence a check with an allow-list unless the orchestrator approves; `i18n-allow.json` entries need a reason.

## 7. Migrating the source repository's 15 TSV catalogs to JSON (P6.6)

### Source format (read from the source repository, `crates/ui-egui/src/i18n/`)
- Files: `ar cs de el es fr hu it ko pt_br ru sv tr uk zh` `.tsv` (15 languages; English is the key language, no file). Each ≈ 1,000–1,350 lines, UTF-8.
- Header: leading `#` comment lines (title, licence, provenance note, a column description line, notes on plural/context rules). Blank lines and `#` lines are ignored.
- **Three tab-separated columns:** `context<TAB>English source<TAB>translation`.
  - `context` empty = ordinary label (the vast majority). `menu` = menu heading (≈ 30 rows per file). `@plural` = plural row: the source and the translation hold the forms separated by `|`, with `{n}`; the form count per language is fixed by a plural function (en/de/es/it/sv/el/pt-BR/fr: 2; cs: 3; uk/ru: 3 (one, few, many); ar: 6; ko/hu/tr/zh: 1 or 2 depending on the file). Examples: `@plural⇥{n} contributor⇥{n} colaborador|{n} colaboradores`.
  - Placeholders are named `{n}`, `{color}`, `{name}`; the source rejects malformed rows (≠ 3 columns, empty key or value) and duplicate `(context, key)`.
  - Some keys begin/end with spaces (e.g. `"  Cancel  "`, `" or ["`) because the UI pads labels; the migration **trims** both key and value and moves padding into the component's CSS (`px-*`), updating the call sites' keys accordingly (`"Cancel"`). Keys that differ only by padding collapse to one; if their translations differ, keep the longest meaningful one and report the conflict.
- Header lines name the old product and credit external authors — **drop all header lines**; do not copy author handles, licence blurbs naming people, or provenance comments into JSON.

### Procedure (`migrate-tsv.ts`, run once per language by `i18n-engineer`)
1. Read the TSV with a strict parser (tab split, exactly 3 columns, skip `#`/empty). Collect parse errors, do not guess.
2. Route rows: context `""` → `messages`; `menu` → `menu`; `@plural` → `plurals` (split on `|`, validate form count against `languages.ts`, normalise Korean/Chinese/Hungarian/Turkish to CLDR categories).
3. **Re-key to the BidCad English source**: the new UI strings are written fresh in BidCad; for each BidCad key (from `source.json`), find the source row by exact English match; if no exact match, try normalised match (trim, collapse spaces, case-insensitive, ellipsis `...`→`…`). Rows that match nothing are **not** imported (they belong to egui-only UI) and are listed in `migration-report.md` (temp, delete after reading). Never invent translations; machine-translation of missing keys is allowed only for `es` at launch and marked for human review in the PR description, not in the file.
4. **Remove strings naming the old product** (by the source's own spelling variants, its sibling apps, company, website, community links, contributor lists, "About"/credits/"Join us" rows and the `{contributors} · {commits}` family): drop the row entirely if the UI string no longer exists in BidCad; otherwise rewrite the English key to use `BidCad` or a neutral phrase and re-translate replacing the name. Run `cargo xtask branding` and the §6 branding check to prove zero findings, including in non-Latin scripts (Cyrillic/Greek transliterations of the old name!).
5. Keep command ids, keywords and technology names unchanged in values (as the source did) — verify with check §6.8.
6. Write `catalogs/<code>.json` with sorted keys; run `pnpm --filter i18n check`. Coverage report goes to the PR description, not into the repo.
7. Do **not** touch the source repository; do not commit the TSV files (they are read-only inputs from the source repository).
8. Language names in the picker are endonyms stored in `languages.ts` (Español, Deutsch, Français, Italiano, Português (Brasil), Čeština, Русский, Українська, Ελληνικά, Magyar, Svenska, Türkçe, العربية, 한국어, 简体中文) — original data, not translations. Korean needs a Hangul-capable font; Arabic needs RTL and an Arabic-capable font: check the font stack (open-licence fonts from `apps/web/public/fonts`) before enabling a language in the picker. A language is only listed once it passes its coverage threshold.

## 8. Adding a language later
1. Add a row in `languages.ts` (code BCP-47, endonym, `dir`, CLDR plural categories, coverage threshold).
2. Create `catalogs/<code>.json` (start with `{ "language": "<code>", "messages": {}, "menu": {}, "plurals": {} }`).
3. Translate; run the check; add a Vitest test that renders a sample component in that language (and RTL layout screenshot for rtl languages in Playwright).
4. No code changes elsewhere: the picker, lazy import map and `<html lang>` handling are data-driven.

## 9. Testing
- Unit (Vitest, node env): `format` edge cases (missing/extra/duplicate placeholders, `{{`, unicode, value containing `{n}`), each language's plural selection for n in {0,1,2,3,4,5,11,21,22,100,1.5} compared against hand-written CLDR expectations, `auto` locale resolution, fallback to English.
- Component tests: wrap in `I18nProvider` with a fake catalog; assert text, `lang`, `dir`; assert no raw `{…}` placeholders remain in rendered DOM.
- Check script has its own fixtures (good and bad catalogs).
- Run scoped: `scripts/test-scope.sh ts i18n`.

## 10. Pitfalls
- Interpolating inside the key (`t(\`Layer ${name} is locked\`)`): defeats extraction and lookup. Use params.
- Translating command ids, keywords, sysvars, layer names, or drawing text. Prompts typed by users must work identically in every language.
- Using `toLocaleString()` for drawing values (engine formats them).
- Plural by hand (`n === 1 ? … : …`): use `t.plural`.
- Forgetting RTL logical properties; hard-coded `left/right`, `ml-*`.
- Importing all catalogs statically (bundle bloat); catalogs must be lazy.
- Trailing/leading spaces in keys; fancy quotes inconsistently typed; ellipsis written as three dots.
- Copying the source TSV headers, credit lines, or any string that names the old product, its site or community.
- Hand-editing `keys.gen.ts`/`source.json`.

## 11. Done means
- Every new/changed UI string wrapped in `t()`, present in `source.json` and translated in `es`; `pnpm --filter i18n extract` and `check` clean; `scripts/test-scope.sh ts i18n` and the touched web tests green.
- For migrations: each migrated catalog passes all checks, branding scan has zero findings, coverage numbers reported to the orchestrator, temp reports deleted, the source repository untouched.
