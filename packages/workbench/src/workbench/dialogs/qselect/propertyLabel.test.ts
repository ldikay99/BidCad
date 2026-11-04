import { createI18n } from "@bidcad/i18n";
import { loadCatalog } from "@bidcad/i18n/loaders";
import { describe, expect, it } from "vitest";
import { propertyLabel } from "./propertyLabel.ts";

const spanish = createI18n({ locale: "es", catalogs: { es: await loadCatalog("es") } });
const english = createI18n({ locale: "en" });

describe("propertyLabel", () => {
  it("translates the coordinates of a point into the language in force", () => {
    expect(propertyLabel("centerX", spanish.t)).toBe("Centro X");
    expect(propertyLabel("centerY", spanish.t)).toBe("Centro Y");
    expect(propertyLabel("aX", spanish.t)).toBe("Punto A X");
    expect(propertyLabel("bZ", spanish.t)).toBe("Punto B Z");
    expect(propertyLabel("insertY", spanish.t)).toBe("Inserción Y");
  });

  it("translates the named properties", () => {
    expect(propertyLabel("circumference", spanish.t)).toBe("Circunferencia");
    expect(propertyLabel("ltscale", spanish.t)).toBe("Escala del tipo de línea");
    expect(propertyLabel("arcLength", spanish.t)).toBe("Longitud de arco");
  });

  it("keeps English words in English", () => {
    expect(propertyLabel("centerX", english.t)).toBe("Center X");
    expect(propertyLabel("circumference", english.t)).toBe("Circumference");
  });

  it("shows a name the table does not know as the engine names it", () => {
    expect(propertyLabel("someEngineField", spanish.t)).toBe("someEngineField");
    expect(propertyLabel("qX", spanish.t)).toBe("qX");
  });
});
