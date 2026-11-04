// The catalog check. English completeness is an error (catalogs/en.json must mirror the source keys);
// a non-English catalog that misses keys is only a coverage warning (REGLAS R-43).
// Usage: node scripts/check.ts   (pnpm --filter @bidcad/i18n check)
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import type { Catalog } from "../src/index.ts";
import { LANGUAGES } from "../src/languages.ts";
import { CATALOG_DIR, scanSources } from "./scan.ts";

export interface Coverage {
  readonly total: number;
  readonly missing: readonly string[];
  /** Share of the source keys the catalog translates, 0 to 100. */
  readonly percent: number;
}

/** The source keys (messages and plurals) a catalog does not translate. Pure. */
export function catalogCoverage(
  catalog: Catalog,
  messages: readonly string[],
  plurals: readonly string[],
): Coverage {
  const missing = [
    ...messages.filter((key) => !(key in catalog.messages)),
    ...plurals.filter((key) => !(key in (catalog.plurals ?? {}))),
  ];
  const total = messages.length + plurals.length;
  const percent = total === 0 ? 100 : Math.round(((total - missing.length) / total) * 1000) / 10;
  return { total, missing, percent };
}

/** The warning line for an incomplete catalog, or `null` when it is complete. */
export function coverageWarning(code: string, coverage: Coverage): string | null {
  if (coverage.missing.length === 0) return null;
  return `catalogs/${code}.json: ${coverage.percent}% translated, ${coverage.missing.length} of ${coverage.total} keys missing (warning only)`;
}

/** Errors that fail the check: the English catalog must have every key of the source. */
export function englishErrors(
  english: Catalog,
  messages: readonly string[],
  plurals: readonly string[],
): string[] {
  return catalogCoverage(english, messages, plurals).missing.map(
    (key) => `catalogs/en.json: missing ${JSON.stringify(key)}`,
  );
}

function load(code: string): Catalog {
  return JSON.parse(readFileSync(join(CATALOG_DIR, `${code}.json`), "utf8")) as Catalog;
}

function main(): number {
  const scan = scanSources();
  const errors = [...scan.errors, ...englishErrors(load("en"), scan.messages, scan.plurals)];
  for (const language of LANGUAGES) {
    if (language.code === "en") continue;
    const coverage = catalogCoverage(load(language.code), scan.messages, scan.plurals);
    const warning = coverageWarning(language.code, coverage);
    if (warning !== null) process.stderr.write(`warning: ${warning}\n`);
  }
  for (const error of errors) process.stderr.write(`error: ${error}\n`);
  return errors.length === 0 ? 0 : 1;
}

if (process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exit(main());
}
