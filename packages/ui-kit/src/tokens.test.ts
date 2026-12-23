import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  BREAKPOINTS,
  CANVAS_TOKENS,
  COLOR_TOKENS,
  cssVar,
  isAtLeast,
  MEDIA_QUERIES,
  SCALE_TOKENS,
  TOUCH_TARGET_PX,
  type WIDTH_CLASSES,
  widthClassFor,
} from "./tokens.ts";

const css = readFileSync(new URL("./tokens.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");

interface Rule {
  selector: string;
  decls: Record<string, string>;
}

function parseDecls(text: string): Record<string, string> {
  const decls: Record<string, string> = {};
  for (const part of text.split(";")) {
    const colon = part.indexOf(":");
    if (colon === -1) continue;
    decls[part.slice(0, colon).trim()] = part.slice(colon + 1).trim();
  }
  return decls;
}

function parseRules(source: string): Rule[] {
  const rules: Rule[] = [];
  const stack: string[] = [];
  let buffer = "";
  for (const char of source) {
    if (char === "{") {
      stack.push(buffer.trim().replace(/\s+/g, " "));
      buffer = "";
    } else if (char === "}") {
      const selector = stack.pop() ?? "";
      rules.push({ selector: [...stack, selector].join(" > "), decls: parseDecls(buffer) });
      buffer = "";
    } else {
      buffer += char;
    }
  }
  return rules;
}

const theme = readFileSync(new URL("./theme.css", import.meta.url), "utf8");
const rules = parseRules(css);

function rule(selector: string): Record<string, string> {
  const found = rules.find((r) => r.selector === selector);
  if (found === undefined) throw new Error(`rule not found: ${selector}`);
  return found.decls;
}

const SCOPE = ".bidcad-root";
const DARK = rule(`${SCOPE}, ${SCOPE}[data-theme="dark"]`);
const LIGHT = rule(`${SCOPE}[data-theme="light"]`);

const expectedColors = COLOR_TOKENS.map(cssVar).sort();

function colorKeys(decls: Record<string, string>): string[] {
  return Object.keys(decls)
    .filter((key) => key.startsWith("--bc-"))
    .sort();
}

function luminance(hex: string): number {
  const channel = (offset: number) => {
    const value = Number.parseInt(hex.slice(offset, offset + 2), 16) / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

describe("design tokens", () => {
  it("dark and light themes define the same colour tokens", () => {
    expect(colorKeys(DARK)).toEqual(expectedColors);
    expect(colorKeys(LIGHT)).toEqual(expectedColors);
  });

  it("defines tokens only on the scope element, never on the page", () => {
    for (const { selector } of rules) {
      // An at-rule block ("@media ...") only wraps the rules nested in it; those carry the scope.
      if (selector.startsWith("@") && !selector.includes(" > ")) continue;
      const innermost = selector.split(" > ").pop() ?? "";
      expect(innermost, selector).toMatch(/^\.bidcad-root/);
      expect(selector).not.toMatch(/:root|html|body/);
    }
    expect(css).not.toMatch(/prefers-color-scheme/);
  });

  it("defines every theme-independent scale token once", () => {
    const root = rule(SCOPE);
    for (const name of SCALE_TOKENS) expect(root, name).toHaveProperty(cssVar(name));
    expect(colorKeys(root)).toEqual(SCALE_TOKENS.map(cssVar).sort());
  });

  it("canvas tokens are colour tokens", () => {
    for (const name of CANVAS_TOKENS) expect(COLOR_TOKENS).toContain(name);
  });

  it("uses a dense desktop UI font size, multiplied by the UI scale (1 by default)", () => {
    expect(rule(SCOPE)["--bc-font-size-ui"]).toBe("calc(12px * var(--bc-ui-scale))");
    expect(rule(SCOPE)["--bc-ui-scale"]).toBe("1");
    expect(rule(SCOPE)["--bc-control-height"]).toBe("calc(24px * var(--bc-ui-scale))");
  });

  it("maps only existing tokens in the Tailwind theme", () => {
    const used = [...theme.matchAll(/var\((--bc-[a-z0-9-]+)\)/g)].map((m) => m[1]);
    const known = new Set([...COLOR_TOKENS, ...SCALE_TOKENS].map(cssVar));
    expect(used.length).toBeGreaterThan(20);
    for (const name of used) expect(known.has(name as `--bc-${string}`), String(name)).toBe(true);
  });

  const PAIRS: readonly [string, string][] = [
    ["text", "chrome"],
    ["text", "panel"],
    ["text", "field"],
    ["text", "control"],
    ["text-dim", "panel"],
    ["text-dim", "chrome"],
    ["text-faint", "panel"],
    ["text-on-accent", "accent"],
    ["cmd-text", "cmd-bg"],
    ["cmd-prompt", "cmd-bg"],
    ["cmd-keyword", "cmd-bg"],
    ["accent", "panel"],
    ["danger", "panel"],
    ["warn", "panel"],
  ];

  // Non-text contrast (WCAG 1.4.11): the scrollbar thumb must stand out from its track.
  const GRAPHICS_PAIRS: readonly [string, string][] = [
    ["scrollbar-thumb", "scrollbar-track"],
    ["scrollbar-thumb-hover", "scrollbar-track"],
  ];

  for (const [themeName, decls] of [
    ["dark", DARK],
    ["light", LIGHT],
  ] as const) {
    it(`meets 4.5:1 text contrast in the ${themeName} theme`, () => {
      for (const [fg, bg] of PAIRS) {
        const ratio = contrast(decls[`--bc-${fg}`] ?? "", decls[`--bc-${bg}`] ?? "");
        expect(ratio, `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    });

    it(`meets 3:1 contrast for the scrollbar thumb in the ${themeName} theme`, () => {
      for (const [fg, bg] of GRAPHICS_PAIRS) {
        const ratio = contrast(decls[`--bc-${fg}`] ?? "", decls[`--bc-${bg}`] ?? "");
        expect(ratio, `${fg} on ${bg}`).toBeGreaterThanOrEqual(3);
      }
    });
  }
});

describe("responsive tokens", () => {
  const px = (value: string | undefined) => Number.parseFloat(value ?? "");

  it("mirrors BREAKPOINTS as --bc-bp-* custom properties", () => {
    const root = rule(SCOPE);
    expect(px(root["--bc-bp-s"])).toBe(BREAKPOINTS.s);
    expect(px(root["--bc-bp-m"])).toBe(BREAKPOINTS.m);
    expect(px(root["--bc-bp-l"])).toBe(BREAKPOINTS.l);
    expect(px(root["--bc-bp-xl"])).toBe(BREAKPOINTS.xl);
    expect(px(root["--bc-bp-large"])).toBe(BREAKPOINTS.large);
    expect(px(root["--bc-bp-short"])).toBe(BREAKPOINTS.short);
  });

  it("uses only breakpoint widths in the media queries of every stylesheet", () => {
    const known = new Set<number>();
    for (const value of Object.values(BREAKPOINTS)) {
      known.add(value);
      known.add(value - 1);
    }
    let found = 0;
    for (const file of ["./tokens.css", "./base.css", "./responsive.css", "./controls.css"]) {
      const text = readFileSync(new URL(file, import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
      for (const match of text.matchAll(/\((?:min|max)-(?:width|height):\s*(\d+)px\)/g)) {
        found += 1;
        expect(known.has(Number(match[1])), `${file}: ${match[0]}`).toBe(true);
      }
    }
    expect(found).toBeGreaterThanOrEqual(3);
  });

  it("keeps MEDIA_QUERIES consistent with the width classes", () => {
    expect(MEDIA_QUERIES.m).toBe("(min-width: 768px)");
    expect(MEDIA_QUERIES.short).toBe("(max-height: 479px)");
    expect(MEDIA_QUERIES.coarse).toBe("(pointer: coarse)");
  });

  it("classifies widths at every boundary", () => {
    const cases: readonly [number, (typeof WIDTH_CLASSES)[number]][] = [
      [0, "xs"],
      [360, "xs"],
      [479, "xs"],
      [480, "s"],
      [767, "s"],
      [768, "m"],
      [1099, "m"],
      [1100, "l"],
      [1439, "l"],
      [1440, "xl"],
      [2560, "xl"],
      [Number.NaN, "xs"],
      [-5, "xs"],
    ];
    for (const [width, expected] of cases) expect(widthClassFor(width), String(width)).toBe(expected);
    expect(isAtLeast("l", "m")).toBe(true);
    expect(isAtLeast("s", "m")).toBe(false);
    expect(isAtLeast("m", "m")).toBe(true);
  });

  it("raises control sizes to the 44 px touch minimum under a coarse pointer", () => {
    expect(TOUCH_TARGET_PX).toBe(44);
    expect(rule(SCOPE)["--bc-touch-target"]).toBe("44px");
    const coarse = rule(`@media (pointer: coarse) > ${SCOPE}`);
    expect(coarse["--bc-control-height"]).toContain("var(--bc-touch-target)");
    for (const name of Object.keys(coarse)) {
      expect(SCALE_TOKENS.map(cssVar), name).toContain(name);
    }
    expect(coarse["--bc-bar-height"]).toContain("48px");
  });

  it("offers a UI scale for large displays", () => {
    expect(rule(`${SCOPE}[data-ui-scale="125"]`)["--bc-ui-scale"]).toBe("1.25");
    expect(rule(`${SCOPE}[data-ui-scale="150"]`)["--bc-ui-scale"]).toBe("1.5");
    const auto = rule(`@media (min-width: 1920px) > ${SCOPE}[data-ui-scale="auto"]`);
    expect(auto["--bc-ui-scale"]).toBe("1.25");
  });

  it("puts drawers between the overlay and menu layers", () => {
    const root = rule(SCOPE);
    expect(Number(root["--bc-z-drawer"])).toBeGreaterThan(Number(root["--bc-z-overlay"]));
    expect(Number(root["--bc-z-drawer"])).toBeLessThan(Number(root["--bc-z-menu"]));
  });
});

describe("themed scrollbars and no system colours (R-40)", () => {
  const base = readFileSync(new URL("./base.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  const controls = readFileSync(new URL("./controls.css", import.meta.url), "utf8").replace(
    /\/\*[\s\S]*?\*\//g,
    "",
  );

  it("colours every scroll container with the scrollbar tokens, thin by default and wide on touch", () => {
    expect(base).toMatch(/scrollbar-color:\s*var\(--bc-scrollbar-thumb\)\s+var\(--bc-scrollbar-track\)/);
    expect(base).toMatch(/scrollbar-width:\s*thin/);
    expect(base).toMatch(/@media \(pointer: coarse\)\s*\{[^@]*scrollbar-width:\s*auto/);
    expect(base).toContain("::-webkit-scrollbar-thumb:hover");
    expect(base).toMatch(/--bc-scrollbar-thumb-hover/);
    expect(rule(`@media (pointer: coarse) > ${SCOPE}`)["--bc-scrollbar-size"]).toBe("16px");
    expect(rule(SCOPE)["--bc-scrollbar-size"]).toBe("8px");
  });

  it("starts no transition for who wants less motion, not even a short one that keeps the old place a frame", () => {
    const less = base.slice(base.indexOf("prefers-reduced-motion"));
    expect(less).toMatch(/transition-duration:\s*0s !important/);
  });

  it("sets accent, caret and selection from tokens and never leaves them to the system", () => {
    expect(base).toMatch(/accent-color:\s*var\(--bc-accent\)/);
    expect(base).toMatch(/caret-color:\s*var\(--bc-accent\)/);
    expect(base).toContain("::selection");
    expect(base).toContain(":-webkit-autofill");
    for (const text of [base, controls, css]) {
      expect(text).not.toMatch(/accent-color:\s*auto/);
      expect(text).not.toMatch(/(?:^|[^-])color-scheme:\s*(?:normal|light dark|dark light)/);
      expect(text).not.toMatch(
        /\b(?:Highlight|HighlightText|ButtonFace|Canvas|CanvasText|AccentColor|Field|FieldText|GrayText)\b/,
      );
    }
  });

  it("pins color-scheme to the active theme, so the engine never follows the operating system", () => {
    expect(DARK["color-scheme"]).toBe("dark");
    expect(LIGHT["color-scheme"]).toBe("light");
  });

  it("scopes every rule of the controls stylesheet under .bidcad-root", () => {
    for (const { selector } of parseRules(controls)) {
      if (selector.startsWith("@")) continue;
      expect(selector, selector).toMatch(/^(?:\.bidcad-root|from|to)\b/);
    }
  });
});
