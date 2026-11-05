import { createI18n } from "@bidcad/i18n";
import { describe, expect, it } from "vitest";
import { hintTexts, nextHint } from "./hints.ts";

describe("command hints", () => {
  const hints = hintTexts(createI18n({ locale: "en" }).t);

  it("is a short list of distinct one-line hints", () => {
    expect(hints.length).toBeGreaterThanOrEqual(8);
    expect(new Set(hints).size).toBe(hints.length);
    for (const hint of hints) {
      expect(hint.length).toBeLessThan(60);
      expect(hint).not.toContain("\n");
    }
  });

  it("includes the two examples of the brief", () => {
    expect(hints).toContain("Type L for Line");
    expect(hints).toContain("Press F8 for Ortho");
  });

  it("rotates through the list and wraps", () => {
    expect(nextHint(0, 3)).toBe(1);
    expect(nextHint(2, 3)).toBe(0);
    expect(nextHint(0, 1)).toBe(0);
    expect(nextHint(0, 0)).toBe(0);
  });
});
