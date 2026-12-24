import { describe, expect, it } from "vitest";
import type { PdfView } from "./contract.ts";
import { sureWords } from "./words.ts";

const say = (text: string) => text;
const i18n = {
  t: say,
  tp: (key: string, n: number) => (key.split("|")[n === 1 ? 0 : 1] ?? key).replace("{n}", String(n)),
};

const view = (sure: PdfView["sure"], agree = 0, disagree = 0): PdfView => ({
  area: [
    [0, 0],
    [1, 1],
  ],
  ratio: 32,
  sure,
  agree,
  disagree,
});

describe("how sure the scale of a view is", () => {
  it("says what the dimensions on the drawing say", () => {
    expect(sureWords(i18n, view("sure"))).toBe("The scale is sure");
    expect(sureWords(i18n, view("sure", 3))).toBe("The scale is sure: 3 dimensions agree");
    expect(sureWords(i18n, view("likely", 1))).toBe(
      "The scale is likely, by 1 dimension: check a known length",
    );
    expect(sureWords(i18n, view("likely", 0, 2))).toBe(
      "The scale is likely: its dimensions do not tell. Check a known length",
    );
    expect(sureWords(i18n, view("likely"))).toBe(
      "The scale is likely: there is no dimension to check it with",
    );
    expect(sureWords(i18n, view("doubtful", 1, 2))).toBe(
      "The scale is doubtful: its dimensions say something else",
    );
    expect(sureWords(i18n, view("unknown"))).toBe("Scale unknown: it came in at its paper size");
  });
});
