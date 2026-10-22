import { describe, expect, it } from "vitest";
import {
  checkMemoryDir,
  checkMemoryText,
  forbiddenReason,
  importTsv,
  MEMORY_DIR,
  MEMORY_LANGUAGES,
  renderMemory,
  suggest,
} from "../scripts/memory.ts";

const SOURCE = [
  "# Comment line that names CADCraft and its licence",
  "",
  "\tCancel\tCancelar",
  "menu\tDimension\tAcotar",
  "@plural\t{n} layer\t{n} capa|{n} capas",
  "\tJoin the ArtCraft Discord…\tÚnete",
  "\tLine\tLínea\textra",
  "\tAbout CADCraft\tAcerca de CADCraft",
  "\tOpen\tAbrir",
  "\tOpen\tAbrir",
  "\tOpen\tAbrir más",
  "\tZoom\t",
  "bogus\tX\tY",
  "\tVisit https://example.com\tVisita",
  "\tShow contributors\tMostrar colaboradores",
  "\tHelp\tAyuda de CADCraft",
].join("\n");

describe("importTsv", () => {
  const report = importTsv(SOURCE, "xx");

  it("skips comments and blank lines and counts data rows", () => {
    expect(report.rows).toBe(14);
  });

  it("keeps clean rows keyed by context and trimmed English source", () => {
    expect(report.entries).toEqual({
      "|Cancel": "Cancelar",
      "menu|Dimension": "Acotar",
      "@plural|{n} layer": "{n} capa|{n} capas",
      "|Open": "Abrir más",
    });
  });

  it("drops rows naming the source product, its website or its contributors, by reason", () => {
    expect(report.dropped).toEqual({ "product-name": 3, website: 1, contributors: 1 });
  });

  it("reports malformed rows instead of guessing", () => {
    expect(report.malformed).toEqual([
      "line 7: 4 columns",
      "line 12: empty key or value",
      'line 13: unknown context "bogus"',
    ]);
  });

  it("collapses identical duplicates and keeps the longest translation of a conflict", () => {
    expect(report.duplicates).toBe(1);
    expect(report.conflicts).toBe(1);
  });

  it("keeps the kept/dropped/malformed/duplicate accounting exact", () => {
    const dropped = Object.values(report.dropped).reduce((a, b) => a + b, 0);
    expect(report.kept + dropped + report.malformed.length + report.duplicates + report.conflicts).toBe(
      report.rows,
    );
  });
});

describe("forbiddenReason", () => {
  it("flags product, company-chat and website names case-insensitively", () => {
    expect(forbiddenReason("Quit cadcraft", "source")).toBe("product-name");
    expect(forbiddenReason("Join the DISCORD", "source")).toBe("product-name");
    expect(forbiddenReason("Not affiliated with Autodesk", "source")).toBe("product-name");
    expect(forbiddenReason("See https://example.org", "translation")).toBe("website");
    expect(forbiddenReason("craft-kit", "translation")).toBe("product-name");
  });

  it("applies contributor, credit, version-control and licence rules to the English side only", () => {
    expect(forbiddenReason("No contributor data", "source")).toBe("contributors");
    expect(forbiddenReason("Model credits", "source")).toBe("credits");
    expect(forbiddenReason("Last commit", "source")).toBe("version-control");
    expect(forbiddenReason("MIT OR Apache-2.0", "source")).toBe("licence");
    expect(forbiddenReason("Mit Abstand", "translation")).toBeUndefined();
  });

  it("keeps ordinary CAD vocabulary", () => {
    expect(forbiddenReason("Join", "source")).toBeUndefined();
    expect(forbiddenReason("Select at least two objects to join.", "source")).toBeUndefined();
    expect(forbiddenReason("Dimension", "source")).toBeUndefined();
  });
});

describe("suggest", () => {
  it("pre-fills an exact match from the memory", () => {
    expect(suggest("es", "Cancel")).toBe("Cancelar");
    expect(suggest("es", "  Cancel  ")).toBe("Cancelar");
  });

  it("separates contexts: a menu heading is not an ordinary label", () => {
    expect(suggest("el", "Dimension", "menu")).toBe("Διαστασιολόγηση");
    expect(suggest("el", "Dimension")).not.toBe("Διαστασιολόγηση");
  });

  it("matches ellipsis and whitespace loosely when the match is unambiguous", () => {
    expect(suggest("es", "Attach DWG…")).toBe("Adjuntar DWG...");
    expect(suggest("es", "Attach   DWG...")).toBe("Adjuntar DWG...");
  });

  it("returns undefined for unknown sources, contexts and languages", () => {
    expect(suggest("es", "A sentence the memory has never seen")).toBeUndefined();
    expect(suggest("es", "Cancel", "tooltip")).toBeUndefined();
    expect(suggest("xx", "Cancel")).toBeUndefined();
    expect(suggest("../es", "Cancel")).toBeUndefined();
  });
});

describe("checkMemoryText", () => {
  it("accepts canonical, clean memory text", () => {
    expect(
      checkMemoryText(renderMemory({ "|Cancel": "Cancelar", "menu|Draw": "Dibujo" }), "ok.json"),
    ).toEqual([]);
  });

  it("reports unparsable JSON", () => {
    expect(checkMemoryText("{", "bad.json")[0]).toContain("does not parse");
  });

  it("reports empty and padded values", () => {
    const empty = checkMemoryText('{\n  "|Cancel": ""\n}\n', "e.json");
    expect(empty.some((p) => p.includes("empty or non-string value"))).toBe(true);
    const padded = checkMemoryText('{\n  "|Cancel": " Cancelar"\n}\n', "p.json");
    expect(padded.some((p) => p.includes("padded value"))).toBe(true);
  });

  it("reports forbidden tokens on either side", () => {
    expect(checkMemoryText(renderMemory({ "|Help": "Ayuda de CADCraft" }), "t.json")).toEqual([
      't.json: forbidden translation (product-name) for "|Help"',
    ]);
    expect(checkMemoryText(renderMemory({ "|Show contributors": "Mostrar" }), "s.json")).toEqual([
      's.json: forbidden source (contributors) "|Show contributors"',
    ]);
  });

  it("reports an unknown context and non-canonical ordering", () => {
    expect(checkMemoryText(renderMemory({ "tooltip|Cancel": "Cancelar" }), "c.json")[0]).toContain(
      "bad context",
    );
    const unsorted = '{"|Open":"Abrir","|Cancel":"Cancelar"}';
    expect(checkMemoryText(unsorted, "u.json")).toEqual([
      "u.json: not in canonical form (sorted keys, 2-space JSON, trailing newline)",
    ]);
  });
});

describe("committed memory", () => {
  it("has one clean, canonical file per launch-migrated language", () => {
    expect(MEMORY_LANGUAGES).toHaveLength(15);
    expect(checkMemoryDir(MEMORY_DIR)).toEqual([]);
  });
});
