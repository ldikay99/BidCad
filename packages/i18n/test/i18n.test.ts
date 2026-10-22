import { describe, expect, it } from "vitest";
import { type Catalog, createI18n } from "../src/index.ts";
import { resolveLanguage } from "../src/languages.ts";
import { pluralCategories, pluralFormIndex } from "../src/plural.ts";

const es: Catalog = {
  language: "es",
  messages: { Apply: "Aplicar", "Layer {name} is locked": "La capa {name} está bloqueada" },
  plurals: { "{n} object|{n} objects": ["{n} objeto", "{n} objetos"] },
};

function make(locale: string, catalogs?: Record<string, Catalog>) {
  return createI18n<string, string>(catalogs === undefined ? { locale } : { locale, catalogs });
}

describe("createI18n", () => {
  it("uses the source text for English and for unknown keys", () => {
    const i18n = make("en");
    expect(i18n.t("Apply")).toBe("Apply");
    expect(make("es", { es }).t("Unknown key")).toBe("Unknown key");
  });

  it("translates and interpolates", () => {
    const i18n = make("es", { es });
    expect(i18n.t("Apply")).toBe("Aplicar");
    expect(i18n.t("Layer {name} is locked", { name: "Muros" })).toBe("La capa Muros está bloqueada");
  });

  it("finds a catalog by primary subtag", () => {
    expect(make("es-CO", { es }).t("Apply")).toBe("Aplicar");
  });

  it("falls back to the English forms when a plural is untranslated", () => {
    const i18n = make("en");
    expect(i18n.tp("{n} object|{n} objects", 1)).toBe("1 object");
    expect(i18n.tp("{n} object|{n} objects", 0)).toBe("0 objects");
    expect(i18n.tp("{n} object|{n} objects", 2)).toBe("2 objects");
    expect(i18n.tp("{n} object|{n} objects", 1500)).toBe("1,500 objects");
  });

  it("translates plurals", () => {
    const i18n = make("es", { es });
    expect(i18n.tp("{n} object|{n} objects", 1)).toBe("1 objeto");
    expect(i18n.tp("{n} object|{n} objects", 5)).toBe("5 objetos");
    expect(i18n.tp("{n} object|{n} objects", 1_000_000)).toBe("1.000.000 objetos");
  });
});

describe("plural rules", () => {
  it("uses CLDR categories in order", () => {
    expect(pluralCategories("en")).toEqual(["one", "other"]);
    expect(pluralCategories("ru")).toEqual(["one", "few", "many", "other"]);
  });

  it("selects form indices", () => {
    expect(pluralFormIndex("en", 1, 2)).toBe(0);
    expect(pluralFormIndex("en", 2, 2)).toBe(1);
    expect(pluralFormIndex("ru", 3, 4)).toBe(1);
    expect(pluralFormIndex("ru", 5, 4)).toBe(2);
    expect(pluralFormIndex("zh", 5, 1)).toBe(0);
  });
});

describe("resolveLanguage", () => {
  it("maps preferences to a supported language", () => {
    expect(resolveLanguage(["es-CO", "en"])).toBe("es");
    expect(resolveLanguage(["fr-FR", "es"])).toBe("es");
    expect(resolveLanguage(["fr-FR"])).toBe("en");
    expect(resolveLanguage([])).toBe("en");
  });
});
