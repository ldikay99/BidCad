import { describe, expect, it } from "vitest";
import { resolvedRgb, swatchColor } from "./format.ts";

describe("swatchColor", () => {
  it("uses the colour the engine resolved when there is one", () => {
    expect(swatchColor({ kind: "index", value: 30 }, "#ff7f00")).toBe("#ff7f00");
    expect(swatchColor({ kind: "byLayer" }, "#12ab34")).toBe("#12ab34");
    expect(swatchColor({ kind: "index", value: 7 }, "#ffffff")).toBe("#ffffff");
  });

  it("falls back to the approximation only where the engine gave no colour", () => {
    expect(swatchColor({ kind: "index", value: 1 })).toBe("#ff0000");
    expect(swatchColor({ kind: "index", value: 7 })).toBe("var(--bc-text)");
    expect(swatchColor({ kind: "rgb", value: "#0a0b0c" })).toBe("#0a0b0c");
    expect(swatchColor({ kind: "byLayer" })).toBeNull();
    expect(swatchColor({ kind: "byBlock" }, undefined)).toBeNull();
  });

  it("ignores a resolved colour that is not #rrggbb", () => {
    expect(resolvedRgb("red")).toBeUndefined();
    expect(resolvedRgb("#fff")).toBeUndefined();
    expect(resolvedRgb(null)).toBeUndefined();
    expect(resolvedRgb("#AbCdEf")).toBe("#AbCdEf");
    expect(swatchColor({ kind: "index", value: 1 }, "url(x)")).toBe("#ff0000");
  });
});
