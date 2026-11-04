import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const strip = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, "");
const responsive = strip(readFileSync(new URL("./responsive.css", import.meta.url), "utf8"));
const base = strip(readFileSync(new URL("./base.css", import.meta.url), "utf8"));
const tokens = strip(readFileSync(new URL("./tokens.css", import.meta.url), "utf8"));

describe("responsive.css", () => {
  it("scopes every style rule under .bidcad-root", () => {
    // Selector lists end at "{" and start after "}" or ";" or the start of the file or an @media block.
    const selectors = [...responsive.matchAll(/(?:^|[}{])\s*([^@{}%\s][^{}]*)\{/g)].map((m) =>
      (m[1] ?? "").trim(),
    );
    const rules = selectors.filter((s) => s !== "" && !/^(from|to|\d+%)$/.test(s));
    expect(rules.length).toBeGreaterThan(30);
    for (const selector of rules) {
      for (const part of selector.split(",")) expect(part.trim(), part).toMatch(/^\.bidcad-root\b/);
    }
  });

  it("takes every colour and size from tokens, with no literal colour", () => {
    expect(responsive).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
    expect(responsive).not.toMatch(/\brgba?\((?!0 0 0 \/ \d+%\))/);
    expect(responsive).not.toMatch(/\bhsl\(/);
    const used = new Set([...responsive.matchAll(/var\((--bc-[a-z0-9-]+)/g)].map((m) => m[1]));
    for (const name of used) {
      if (["--bc-drawer-from", "--bc-drawer-size"].includes(String(name))) continue;
      expect(tokens, String(name)).toContain(`${name}:`);
    }
  });

  it("animates only with the motion token, and the token is at most 200 ms", () => {
    const declarations = [...responsive.matchAll(/animation:\s*([^;]+);/g)].map((m) => m[1] ?? "");
    expect(declarations.length).toBeGreaterThan(3);
    for (const declaration of declarations) expect(declaration).toContain("var(--bc-motion)");
    const motion = /--bc-motion:\s*(\d+)ms/.exec(tokens);
    expect(Number(motion?.[1])).toBeLessThanOrEqual(200);
  });

  it("is covered by the reduced-motion rule of base.css", () => {
    expect(base).toMatch(/@media \(prefers-reduced-motion: reduce\)\s*\{[^}]*\.bidcad-root \*/);
    expect(base).toMatch(/animation-duration:\s*0\.01ms/);
  });

  it("clears every safe-area inset a drawer or sheet can touch", () => {
    for (const inset of ["--bc-safe-top", "--bc-safe-right", "--bc-safe-bottom", "--bc-safe-left"]) {
      expect(responsive, inset).toContain(`var(${inset})`);
    }
    expect(tokens).toContain("env(safe-area-inset-top");
  });

  it("limits side drawers to 70 % of the width on short viewports", () => {
    expect(responsive).toMatch(/@media \(max-height: 479px\)[\s\S]*max-width:\s*70vw/);
  });
});

describe("base.css touch policy", () => {
  it("opts the workbench out of double-tap zoom and pull-to-refresh", () => {
    expect(base).toMatch(/touch-action:\s*manipulation/);
    expect(base).toMatch(/overscroll-behavior:\s*none/);
  });

  it("keeps text fields at 16 px on touch screens so iOS does not zoom on focus", () => {
    expect(base).toMatch(/@media \(pointer: coarse\)[\s\S]*font-size:\s*max\(16px, 1em\)/);
  });
});
