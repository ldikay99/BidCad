import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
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

      it("translates every key used in the source (no missing keys)", () => {
        const missing = scan.messages.filter((key) => !(key in catalog.messages));
        expect(missing).toEqual([]);
        const missingPlurals = scan.plurals.filter((key) => !(key in (catalog.plurals ?? {})));
        expect(missingPlurals).toEqual([]);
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

  it("translates Spanish text differently from English where it matters", () => {
    expect(load("es").messages.File).toBe("Archivo");
    expect(load("es").messages.Undo).toBe("Deshacer");
  });
});
