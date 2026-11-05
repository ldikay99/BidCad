import { describe, expect, it } from "vitest";
import { type FirstRunFacts, needsStartupSetup, showsStartPageOnFirstRun, startupLocale } from "./startup.ts";

describe("startupLocale", () => {
  it("keeps the browser's region when it speaks the interface language", () => {
    expect(startupLocale("en", "en-GB")).toBe("en-GB");
    expect(startupLocale("es", "es-MX")).toBe("es-MX");
    expect(startupLocale("es", "ES_es")).toBe("ES_es");
  });

  it("takes only the region of a browser that speaks another language than the interface", () => {
    expect(startupLocale("en", "es-ES")).toBe("en-ES");
    expect(startupLocale("en", "es-419")).toBe("en-419");
    expect(startupLocale("en", "zh-Hant-TW")).toBe("en-TW");
    expect(startupLocale("es", "en-US")).toBe("es-US");
  });

  it("falls back to the language when the browser gives no locale or no region", () => {
    expect(startupLocale("en", "")).toBe("en");
    expect(startupLocale("es", "")).toBe("es");
    expect(startupLocale("en", "es")).toBe("en");
  });
});

describe("needsStartupSetup", () => {
  it("is not needed for the engine's own inch drawing", () => {
    expect(needsStartupSetup("en")).toBe(false);
    expect(needsStartupSetup("en-US")).toBe(false);
    expect(needsStartupSetup("EN_us")).toBe(false);
  });

  it("is needed for every other locale", () => {
    expect(needsStartupSetup("es")).toBe(true);
    expect(needsStartupSetup("es-ES")).toBe(true);
    expect(needsStartupSetup("en-GB")).toBe(true);
    expect(needsStartupSetup("en-ES")).toBe(true);
  });
});

describe("showsStartPageOnFirstRun", () => {
  const first: FirstRunFacts = {
    localFiles: true,
    automated: false,
    visited: false,
    recentFiles: 0,
    recovered: false,
    docs: [{ dirty: false }],
  };

  it("is the standalone app's first visit with only the engine's untouched drawing", () => {
    expect(showsStartPageOnFirstRun(first)).toBe(true);
  });

  it("is not a later visit, automation, an embedding host or recovered work", () => {
    expect(showsStartPageOnFirstRun({ ...first, visited: true })).toBe(false);
    expect(showsStartPageOnFirstRun({ ...first, automated: true })).toBe(false);
    expect(showsStartPageOnFirstRun({ ...first, localFiles: false })).toBe(false);
    expect(showsStartPageOnFirstRun({ ...first, recovered: true })).toBe(false);
  });

  it("is not when there are recent files or the drawing has changes or company", () => {
    expect(showsStartPageOnFirstRun({ ...first, recentFiles: 1 })).toBe(false);
    expect(showsStartPageOnFirstRun({ ...first, docs: [{ dirty: true }] })).toBe(false);
    expect(showsStartPageOnFirstRun({ ...first, docs: [{ dirty: false }, { dirty: false }] })).toBe(false);
    expect(showsStartPageOnFirstRun({ ...first, docs: [] })).toBe(false);
  });
});
