import postcss from "postcss";
import { describe, expect, it } from "vitest";
import { bidcadScope, scopeSelector } from "./scopeCss.ts";

async function run(css: string, from = "/repo/src/styles/workbench.css"): Promise<string> {
  const result = await postcss([bidcadScope()]).process(css, { from });
  return result.css.replace(/\s+/g, " ").trim();
}

describe("scopeSelector", () => {
  it("prefixes class, element and attribute selectors", () => {
    expect(scopeSelector(".flex")).toEqual([".bidcad-root .flex"]);
    expect(scopeSelector("button")).toEqual([".bidcad-root button"]);
    expect(scopeSelector(".a:hover")).toEqual([".bidcad-root .a:hover"]);
    expect(scopeSelector(":where(.space-x-2 > :not(:last-child))")).toEqual([
      ".bidcad-root :where(.space-x-2 > :not(:last-child))",
    ]);
  });

  it("maps page-level selectors to the scope element", () => {
    for (const selector of [":root", ":host", ":root, :host", "html", "body"]) {
      expect(scopeSelector(selector)).toEqual([".bidcad-root"]);
    }
  });

  it("scopes the universal selector for the element and its descendants", () => {
    expect(scopeSelector("*")).toEqual([".bidcad-root", ".bidcad-root *"]);
    expect(scopeSelector("::before")).toEqual([".bidcad-root ::before"]);
  });

  it("leaves already scoped selectors alone", () => {
    expect(scopeSelector('.bidcad-root[data-theme="light"]')).toEqual(['.bidcad-root[data-theme="light"]']);
  });
});

describe("bidcadScope plugin", () => {
  it("scopes plain, nested at-rule and comma separated rules", async () => {
    const out = await run(
      ".a, .b > i { color: red } @media (hover: hover) { .c:hover { color: blue } } @supports (x: y) { * { --t: 1 } }",
    );
    expect(out).toBe(
      ".bidcad-root .a, .bidcad-root .b > i { color: red } @media (hover: hover) { .bidcad-root .c:hover { color: blue } } @supports (x: y) { .bidcad-root, .bidcad-root * { --t: 1 } }",
    );
  });

  it("moves :root theme variables to the scope", async () => {
    expect(await run(":root, :host { --spacing: .25rem }")).toBe(".bidcad-root { --spacing: .25rem }");
  });

  it("flattens cascade layers and drops layer order statements", async () => {
    const out = await run("@layer theme, base, utilities; @layer utilities { .p-1 { padding: 4px } }");
    expect(out).toBe(".bidcad-root .p-1 { padding: 4px }");
  });

  it("prefixes keyframes and the animations that use them", async () => {
    const out = await run(
      "@keyframes spin { to { transform: rotate(360deg) } } .animate-spin { animation: spin 1s linear infinite } :root { --animate-spin: spin 1s }",
    );
    expect(out).toContain("@keyframes bidcad-spin { to { transform: rotate(360deg) } }");
    expect(out).toContain(".bidcad-root .animate-spin { animation: bidcad-spin 1s linear infinite }");
    expect(out).toContain(".bidcad-root { --animate-spin: bidcad-spin 1s }");
  });

  it("does not scope keyframe steps", async () => {
    const out = await run("@keyframes k { from { opacity: 0 } to { opacity: 1 } }");
    expect(out).toContain("from { opacity: 0 }");
    expect(out).not.toContain(".bidcad-root from");
  });

  it("replaces global @property registrations with declarations inside the scope", async () => {
    const out = await run(
      "@property --tw-x { syntax: '*'; inherits: false; initial-value: 0 } @property --tw-y { syntax: '*'; inherits: false } .a { translate: var(--tw-x) var(--tw-y) }",
    );
    expect(out).not.toContain("@property");
    expect(out).toBe(
      ".bidcad-root, .bidcad-root *, .bidcad-root ::before, .bidcad-root ::after, .bidcad-root ::backdrop { --tw-x: 0; --tw-y: initial } .bidcad-root .a { translate: var(--tw-x) var(--tw-y) }",
    );
  });

  it("leaves nested rules relative to their scoped parent", async () => {
    expect(await run(".a { color: red; &:hover { color: blue } }")).toBe(
      ".bidcad-root .a { color: red; &:hover { color: blue } }",
    );
  });

  it("ignores every stylesheet other than the workbench one", async () => {
    expect(await run("body { margin: 0 }", "/repo/apps/web/src/styles/shell.css")).toBe("body { margin: 0 }");
  });
});
