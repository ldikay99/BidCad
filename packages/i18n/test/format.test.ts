import { describe, expect, it } from "vitest";
import { format, placeholders } from "../src/format.ts";

describe("format", () => {
  it("replaces named placeholders", () => {
    expect(format("Layer {name} has {n} objects", { name: "Walls", n: 3 })).toBe("Layer Walls has 3 objects");
  });

  it("leaves unknown placeholders as written", () => {
    expect(format("Hello {who}", {})).toBe("Hello {who}");
    expect(format("Hello {who}")).toBe("Hello {who}");
  });

  it("never re-scans inserted values", () => {
    expect(format("{a} {b}", { a: "{b}", b: "x" })).toBe("{b} x");
  });

  it("turns doubled braces into literal braces", () => {
    expect(format("{{literal}} {n}", { n: 1 })).toBe("{literal} 1");
  });

  it("keeps stray and malformed braces", () => {
    expect(format("a { b } c } d {")).toBe("a { b } c } d {");
    expect(format("{1bad} {}")).toBe("{1bad} {}");
  });

  it("does not read inherited properties", () => {
    expect(format("{toString}", {})).toBe("{toString}");
  });

  it("returns oversized templates untouched", () => {
    const big = `{n}${"x".repeat(5000)}`;
    expect(format(big, { n: 1 })).toBe(big);
  });

  it("handles unicode", () => {
    expect(format("Capa «{name}» — ✓", { name: "Ñandú" })).toBe("Capa «Ñandú» — ✓");
  });
});

describe("placeholders", () => {
  it("lists distinct names sorted and ignores literal braces", () => {
    expect(placeholders("{b} {a} {b} {{c}}")).toEqual(["a", "b"]);
  });
});
