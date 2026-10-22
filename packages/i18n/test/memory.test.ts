import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  checkMemoryDir,
  checkMemoryText,
  DENYLIST_PATH,
  forbiddenReason,
  importTsv,
  MEMORY_DIR,
  MEMORY_LANGUAGES,
  parseBrandingDenylist,
  renderMemory,
  suggest,
} from "../scripts/memory.ts";

/**
 * Forbidden tokens are never written into this file. The denylist sources are read at runtime and each entry is
 * turned into a sample string that the entry matches, so fixtures name the product only through the denylist.
 */
const DENYLIST_SOURCES = readFileSync(DENYLIST_PATH, "utf8")
  .split(/\r?\n/)
  .map((line) => line.trim())
  .filter((line) => line !== "" && !line.startsWith("#"));

/**
 * Synthesises one string matched by a denylist regular expression. Supports the subset the denylist uses: literal
 * characters, escaped punctuation, `\b`, character classes (first member is taken) and `?`/`*` quantifiers (zero
 * repetitions). Anything else throws, so a new construct fails loudly instead of yielding a wrong sample.
 */
function sampleOf(source: string): string {
  let out = "";
  for (let i = 0; i < source.length; i++) {
    const c = source[i] as string;
    if (c === "\\") {
      const next = source[++i];
      if (next === "b") continue;
      if (next === undefined || /\w/.test(next))
        throw new Error(`unsupported escape in denylist entry ${source}`);
      out += next;
    } else if (c === "[") {
      const close = source.indexOf("]", i);
      const members = source.slice(i + 1, close);
      if (close === -1 || members === "" || members.startsWith("^"))
        throw new Error(`unsupported class in ${source}`);
      const quantifier = source[close + 1];
      i = close;
      if (quantifier === "?" || quantifier === "*") {
        i += 1;
        continue;
      }
      out += members[0];
    } else if ("().|+{}^$?*".includes(c)) {
      throw new Error(`unsupported syntax "${c}" in denylist entry ${source}`);
    } else {
      out += c;
    }
  }
  if (!new RegExp(source, "i").test(out)) throw new Error(`sample ${out} does not match ${source}`);
  return out;
}

/** One sample per denylist entry, in file order. */
const SAMPLES = DENYLIST_SOURCES.map(sampleOf);
/** Two distinct denylist tokens used as product-name fixtures: one plain, one with a separator. */
const PRODUCT = SAMPLES[0] as string;
const OTHER_PRODUCT = SAMPLES[SAMPLES.length - 1] as string;

const SOURCE = [
  "# Comment line with a licence notice",
  "",
  "\tCancel\tCancelar",
  "menu\tDimension\tAcotar",
  "@plural\t{n} layer\t{n} capa|{n} capas",
  `\tJoin the ${OTHER_PRODUCT.toUpperCase()}…\tÚnete`,
  "\tLine\tLínea\textra",
  `\tAbout ${PRODUCT}\tAcerca de ${PRODUCT}`,
  "\tOpen\tAbrir",
  "\tOpen\tAbrir",
  "\tOpen\tAbrir más",
  "\tZoom\t",
  "bogus\tX\tY",
  "\tVisit https://example.com\tVisita",
  "\tShow contributors\tMostrar colaboradores",
  `\tHelp\tAyuda de ${PRODUCT}`,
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

describe("parseBrandingDenylist", () => {
  it("skips comments and blank lines and compiles case-insensitive patterns", () => {
    const patterns = parseBrandingDenylist("# comment\n\nalpha[ _-]?beta\n  gamma  \n");
    expect(patterns.map((p) => p.source)).toEqual(["alpha[ _-]?beta", "gamma"]);
    expect(patterns.every((p) => p.flags.includes("i"))).toBe(true);
    expect(patterns[0]?.test("ALPHA BETA")).toBe(true);
    expect(patterns[1]?.test("Gamma")).toBe(true);
  });

  it("reads the shipped denylist from the repository root", () => {
    expect(DENYLIST_SOURCES.length).toBe(SAMPLES.length);
    expect(DENYLIST_PATH.endsWith("xtask/branding-denylist.txt")).toBe(true);
  });

  it("synthesises samples that match their denylist entry", () => {
    expect(sampleOf("alpha[ _-]?beta")).toBe("alphabeta");
    expect(sampleOf("p[_-]q")).toBe("p_q");
    expect(sampleOf("\\bgam[a-z_]*ma\\b")).toBe("gamma");
    expect(sampleOf("x\\.y")).toBe("x.y");
    expect(() => sampleOf("(a|b)")).toThrow(/unsupported syntax/);
  });
});

describe("forbiddenReason", () => {
  it("flags every denylist entry, case-insensitively, on either side", () => {
    expect(SAMPLES.length).toBeGreaterThan(20);
    for (const sample of SAMPLES) {
      expect(forbiddenReason(`Quit ${sample}`, "source")).toBe("product-name");
      expect(forbiddenReason(`Quit ${sample.toUpperCase()}`, "source")).toBe("product-name");
      expect(forbiddenReason(`Ayuda de ${sample}`, "translation")).toBe("product-name");
    }
  });

  it("flags website addresses on the translation side", () => {
    expect(forbiddenReason("See https://example.org", "translation")).toBe("website");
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
    expect(checkMemoryText(renderMemory({ "|Help": `Ayuda de ${PRODUCT}` }), "t.json")).toEqual([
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
