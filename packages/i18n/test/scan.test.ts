import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { scanSources } from "../scripts/scan.ts";

const dirs: string[] = [];

function project(files: Record<string, string>): string {
  const dir = mkdtempSync(join(tmpdir(), "bidcad-i18n-"));
  dirs.push(dir);
  mkdirSync(join(dir, "src"));
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, "src", name), text);
  return join(dir, "src");
}

afterEach(() => {
  for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true });
});

describe("scanSources", () => {
  it("collects literal keys, including multi-line calls and escapes", () => {
    const src = project({
      "a.tsx": [
        'const a = t("Open");',
        'const b = t(\n  "Layer {name} is locked",\n  { name },\n);',
        'const c = t("Say \\"hi\\" \\u2026");',
        'const d = tp("{n} item|{n} items", 3);',
      ].join("\n"),
    });
    const result = scanSources([src]);
    expect(result.errors).toEqual([]);
    expect(result.messages).toEqual(["Layer {name} is locked", "Open", 'Say "hi" …']);
    expect(result.plurals).toEqual(["{n} item|{n} items"]);
  });

  it("reports dynamic keys and malformed plural sources", () => {
    const src = project({
      "b.ts": ["t(key);", `t(\`x $\{y}\`);`, 'tp("{n} item", 1);', 'tp("one|two", 1);'].join("\n"),
    });
    const result = scanSources([src]);
    expect(result.errors).toHaveLength(4);
    expect(result.errors.some((error) => error.includes("b.ts:1:"))).toBe(true);
  });

  it("ignores other functions, member calls, tests and generated files", () => {
    const src = project({
      "c.ts": 'const x = format("No"); obj.t("No"); const y = at("No"); /x/.test("No");',
      "c.test.ts": 't("Only in tests");',
      "keys.gen.ts": 't("Generated");',
    });
    const result = scanSources([src]);
    expect(result.messages).toEqual([]);
    expect(result.errors).toEqual([]);
  });
});
