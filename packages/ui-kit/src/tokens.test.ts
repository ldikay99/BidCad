import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { CANVAS_TOKENS, COLOR_TOKENS, cssVar, SCALE_TOKENS } from "./tokens.ts";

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

const DARK = rule(':root, :root[data-theme="dark"]');
const LIGHT = rule(':root[data-theme="light"]');
const LIGHT_AUTO = rule("@media (prefers-color-scheme: light) > :root:not([data-theme])");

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
  it("dark, light and system-light themes define the same colour tokens", () => {
    expect(colorKeys(DARK)).toEqual(expectedColors);
    expect(colorKeys(LIGHT)).toEqual(expectedColors);
    expect(colorKeys(LIGHT_AUTO)).toEqual(expectedColors);
  });

  it("system-light is identical to explicit light", () => {
    const strip = (decls: Record<string, string>) => ({ ...decls, "color-scheme": "" });
    expect(strip(LIGHT_AUTO)).toEqual(strip(LIGHT));
  });

  it("defines every theme-independent scale token once", () => {
    const root = rule(":root");
    for (const name of SCALE_TOKENS) expect(root, name).toHaveProperty(cssVar(name));
    expect(colorKeys(root)).toEqual(SCALE_TOKENS.map(cssVar).sort());
  });

  it("canvas tokens are colour tokens", () => {
    for (const name of CANVAS_TOKENS) expect(COLOR_TOKENS).toContain(name);
  });

  it("uses a dense desktop UI font size", () => {
    expect(rule(":root")["--bc-font-size-ui"]).toBe("12px");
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
  }
});
