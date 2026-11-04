// The stylesheet exactly as a host receives it (compiled by Tailwind, then scoped).
import { describe, expect, it } from "vitest";
import css from "./workbench.css?inline";

function allRules(rules: CSSRuleList, found: CSSStyleRule[] = [], inside: string[] = []): CSSStyleRule[] {
  for (const rule of rules) {
    if (rule instanceof CSSStyleRule) found.push(rule);
    else if (rule instanceof CSSGroupingRule)
      allRules(rule.cssRules, found, [...inside, rule.constructor.name]);
  }
  return found;
}

function parse(): CSSStyleSheet {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css);
  return sheet;
}

describe("compiled workbench stylesheet", () => {
  it("is not empty and contains the utilities and the tokens", () => {
    expect(css.length).toBeGreaterThan(5000);
    expect(css).toContain("--bc-chrome");
    expect(css).toContain(".bidcad-root .flex");
  });

  it("scopes every style rule under .bidcad-root", () => {
    const rules = allRules(parse().cssRules);
    expect(rules.length).toBeGreaterThan(100);
    const unscoped = rules.filter(
      (rule) => !rule.selectorText.split(/(?<!\\),/).every((s) => s.trim().startsWith(".bidcad-root")),
    );
    expect(unscoped.map((rule) => rule.selectorText)).toEqual([]);
  });

  it("never selects the page: no :root, :host, html or body selector", () => {
    for (const rule of allRules(parse().cssRules)) {
      expect(rule.selectorText).not.toMatch(/(^|[\s,>+~(])(:root|:host|html|body)([\s,>+~:.[)]|$)/);
    }
  });

  it("emits no cascade layers", () => {
    expect(css).not.toContain("@layer");
  });

  it("registers no document-wide custom property", () => {
    expect(css).not.toContain("@property");
  });

  it("defines custom properties only on the scope element, never on bare selectors", () => {
    for (const rule of allRules(parse().cssRules)) {
      const defines = [...rule.style].some((name) => name.startsWith("--bc-") || name === "--spacing");
      if (defines)
        expect(rule.selectorText).toMatch(
          /^\.bidcad-root(\[data-(theme="(dark|light)"|ui-scale="(125|150|auto)")\])?(,|$)/,
        );
    }
  });

  it("defines the dark and the light theme on the scope element and no system-preference media query", () => {
    expect(css).toMatch(/\.bidcad-root\[data-theme=["']?dark["']?\]/);
    expect(css).toMatch(/\.bidcad-root\[data-theme=["']?light["']?\]/);
    expect(css).not.toContain("prefers-color-scheme");
  });

  it("prefixes every keyframes name", () => {
    for (const match of css.matchAll(/@keyframes\s+([\w-]+)/g)) expect(match[1]).toMatch(/^bidcad-/);
  });
});
