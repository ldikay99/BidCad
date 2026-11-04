import { describe, expect, it } from "vitest";
import { decimalSeparator, localizeDecimals } from "./locale.ts";

describe("decimalSeparator", () => {
  it("follows the locale", () => {
    expect(decimalSeparator("en")).toBe(".");
    expect(decimalSeparator("es")).toBe(",");
  });
});

describe("localizeDecimals", () => {
  it("writes the decimal points of a sample with the Spanish separator", () => {
    expect(localizeDecimals("0.0000", "es")).toBe("0,0000");
    expect(localizeDecimals("0d00'00.000\"", "es")).toBe("0d00'00,000\"");
    expect(localizeDecimals("0'-0.00\"", "es")).toBe("0'-0,00\"");
  });

  it("keeps the English text unchanged", () => {
    expect(localizeDecimals("0.0000", "en")).toBe("0.0000");
  });

  it("changes only points between two digits", () => {
    expect(localizeDecimals("0/4", "es")).toBe("0/4");
    expect(localizeDecimals("0.5g", "es")).toBe("0,5g");
    expect(localizeDecimals("0E+00", "es")).toBe("0E+00");
    expect(localizeDecimals("Ends.", "es")).toBe("Ends.");
    expect(localizeDecimals("1.5.2", "es")).toBe("1,5,2");
  });
});
