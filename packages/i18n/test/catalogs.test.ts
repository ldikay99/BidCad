import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { catalogCoverage, coverageWarning, englishErrors } from "../scripts/check.ts";
import { englishCatalog, renderKeys } from "../scripts/render.ts";
import { CATALOG_DIR, KEYS_FILE, scanSources } from "../scripts/scan.ts";
import { placeholders } from "../src/format.ts";
import type { Catalog } from "../src/index.ts";
import { LANGUAGES } from "../src/languages.ts";
import { pluralCategories } from "../src/plural.ts";

const scan = scanSources();

function load(code: string): Catalog {
  return JSON.parse(readFileSync(join(CATALOG_DIR, `${code}.json`), "utf8")) as Catalog;
}

describe("source scan", () => {
  it("finds only literal t() / tp() keys", () => {
    expect(scan.errors).toEqual([]);
    expect(scan.messages.length).toBeGreaterThan(40);
  });

  it("keeps src/keys.gen.ts in sync (run `pnpm --filter @bidcad/i18n sync`)", () => {
    expect(readFileSync(KEYS_FILE, "utf8")).toBe(renderKeys(scan.messages, scan.plurals));
  });

  it("keeps catalogs/en.json an identity map of the source keys", () => {
    expect(load("en")).toEqual(englishCatalog(scan.messages, scan.plurals));
  });
});

describe("catalog files", () => {
  it("has one catalog per language and no stray files", () => {
    const files = readdirSync(CATALOG_DIR).sort();
    expect(files).toEqual(LANGUAGES.map((language) => `${language.code}.json`).sort());
  });

  for (const language of LANGUAGES) {
    const catalog = load(language.code);

    describe(language.code, () => {
      it("declares its language", () => {
        expect(catalog.language).toBe(language.code);
      });

      // English is the launch language: it must be complete. Other languages are optional (R-43): an
      // incomplete catalog is a coverage warning, never a failure.
      it(language.code === "en" ? "has every key used in the source" : "reports its coverage", () => {
        if (language.code === "en") {
          expect(englishErrors(catalog, scan.messages, scan.plurals)).toEqual([]);
          return;
        }
        const coverage = catalogCoverage(catalog, scan.messages, scan.plurals);
        const warning = coverageWarning(language.code, coverage);
        if (warning !== null) process.stderr.write(`warning: ${warning}\n`);
        expect(coverage.percent).toBeGreaterThanOrEqual(0);
      });

      it("has no unused keys", () => {
        const unused = Object.keys(catalog.messages).filter((key) => !scan.messages.includes(key));
        expect(unused).toEqual([]);
        const unusedPlurals = Object.keys(catalog.plurals ?? {}).filter((key) => !scan.plurals.includes(key));
        expect(unusedPlurals).toEqual([]);
      });

      it("keeps keys sorted and values non-empty and trimmed", () => {
        const keys = Object.keys(catalog.messages);
        expect(keys).toEqual([...keys].sort());
        for (const [key, value] of Object.entries(catalog.messages)) {
          expect(value.trim(), key).toBe(value);
          expect(value, key).not.toBe("");
        }
      });

      it("uses the same placeholders as the source", () => {
        for (const [key, value] of Object.entries(catalog.messages)) {
          expect(placeholders(value), key).toEqual(placeholders(key));
        }
        for (const [key, forms] of Object.entries(catalog.plurals ?? {})) {
          for (const form of forms) {
            expect(placeholders(form), key).toContain("n");
          }
        }
      });

      it("has the plural forms the language needs", () => {
        const categories = pluralCategories(language.code).length;
        for (const [key, forms] of Object.entries(catalog.plurals ?? {})) {
          expect(forms.length, key).toBeGreaterThanOrEqual(Math.min(2, categories));
          expect(forms.length, key).toBeLessThanOrEqual(categories);
        }
      });
    });
  }
});

describe("coverage check", () => {
  const messages = ["Apply", "Cancel", "Close"];
  const plurals = ["{n} object|{n} objects"];
  const partial: Catalog = { language: "xx", messages: { Apply: "A" }, plurals: {} };

  it("gives a warning, not an error, for a non-English catalog that misses keys", () => {
    const coverage = catalogCoverage(partial, messages, plurals);
    expect(coverage.missing).toEqual(["Cancel", "Close", "{n} object|{n} objects"]);
    expect(coverage.percent).toBe(25);
    expect(coverageWarning("xx", coverage)).toBe(
      "catalogs/xx.json: 25% translated, 3 of 4 keys missing (warning only)",
    );
  });

  it("gives no warning for a complete catalog", () => {
    const complete: Catalog = {
      language: "xx",
      messages: { Apply: "A", Cancel: "C", Close: "D" },
      plurals: { "{n} object|{n} objects": ["{n} a", "{n} b"] },
    };
    expect(coverageWarning("xx", catalogCoverage(complete, messages, plurals))).toBeNull();
  });

  it("still fails when the English catalog misses a key", () => {
    expect(englishErrors(partial, messages, plurals)).toEqual([
      'catalogs/en.json: missing "Cancel"',
      'catalogs/en.json: missing "Close"',
      'catalogs/en.json: missing "{n} object|{n} objects"',
    ]);
  });
});
