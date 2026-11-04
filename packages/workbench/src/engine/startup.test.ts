import { describe, expect, it } from "vitest";
import { needsStartupSetup, startupLocale } from "./startup.ts";

describe("startupLocale", () => {
  it("keeps the browser's region when it speaks the interface language", () => {
    expect(startupLocale("en", "en-GB")).toBe("en-GB");
    expect(startupLocale("es", "es-MX")).toBe("es-MX");
    expect(startupLocale("es", "ES_es")).toBe("ES_es");
  });

  it("uses the interface language alone when the browser speaks another one", () => {
    expect(startupLocale("es", "en-US")).toBe("es");
    expect(startupLocale("en", "es-ES")).toBe("en");
  });

  it("falls back to the language when the browser gives no locale", () => {
    expect(startupLocale("es", "")).toBe("es");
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
  });
});
