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

  // Regression (Q.10a-fix): without the responsive stylesheet a phone-width dialog (a Sheet) is unstyled and
  // lands below the viewport, off screen.
  it("includes the responsive rules of the sheet, the drawer and the bottom bar", () => {
    expect(css).toContain(".bidcad-root .bc-sheet");
    expect(css).toContain(".bidcad-root .bc-sheet-footer");
    expect(css).toContain(".bidcad-root .bc-drawer");
    expect(css).toContain(".bidcad-root .bc-bottom-bar");
    expect(css).toContain("@keyframes bidcad-bc-drawer-in");
  });

  // Q.10b: the shell relies on the themed controls (tooltips, popovers, menus) and on the touch policy of the root.
  it("includes the themed controls and the touch policy of the root", () => {
    expect(css).toContain(".bidcad-root .bc-tooltip");
    expect(css).toContain(".bidcad-root .bc-popover");
    expect(css).toContain(".bidcad-root .bc-menu-item");
    const root = allRules(parse().cssRules).filter((rule) => rule.selectorText === ".bidcad-root");
    const declared = (property: string) => root.some((rule) => rule.style.getPropertyValue(property) !== "");
    expect(declared("overscroll-behavior")).toBe(true);
    expect(declared("touch-action")).toBe(true);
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
      // Component-local variables are allowed on component selectors: `--bc-drawer-from` (read by the drawer and
      // sheet keyframes) and anything named `--bc-local-*`. Every other `--bc-*` token lives on the scope element.
      const isLocal = (name: string) => name === "--bc-drawer-from" || name.startsWith("--bc-local-");
      const defines = [...rule.style].some(
        (name) => (name.startsWith("--bc-") && !isLocal(name)) || name === "--spacing",
      );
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
