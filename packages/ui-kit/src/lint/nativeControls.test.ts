import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { blankComments, scanSourceForNativeControls } from "./nativeControls.ts";
import { assertNoNativeControlsInSources, findNativeControlViolations } from "./scanDirectory.ts";

const rules = (source: string) => scanSourceForNativeControls(source, "x.tsx").map((v) => v.rule);

describe("native control scanner", () => {
  it("flags a native select and datalist", () => {
    expect(rules("const a = <select value={v}><option>1</option></select>;")).toEqual(["select"]);
    expect(rules('const a = <input list="u" />; const b = <datalist id="u" />;')).toEqual([
      "list-attribute",
      "datalist",
    ]);
  });

  it("flags native input types and lets text, button and own types pass", () => {
    for (const type of [
      "color",
      "date",
      "time",
      "datetime-local",
      "month",
      "week",
      "number",
      "range",
      "checkbox",
      "radio",
    ]) {
      expect(rules(`const a = <input type="${type}" />;`), type).toEqual(["input-type"]);
      expect(rules(`const a = <input type={"${type}"} />;`), `{${type}}`).toEqual(["input-type"]);
    }
    expect(rules('const a = <input type="text" inputMode="numeric" />;')).toEqual([]);
    expect(rules('const a = <input type="search" />;')).toEqual([]);
    expect(rules("const a = <input type={kind} />;")).toEqual([]);
  });

  it("flags the title attribute on any intrinsic element but not on components or in expressions", () => {
    expect(rules('const a = <button title="Save">S</button>;')).toEqual(["title-attribute"]);
    expect(rules("const a = <span title={label}>x</span>;")).toEqual(["title-attribute"]);
    expect(rules("const a = <svg><title>Icon</title></svg>;")).toEqual(["svg-title"]);
    expect(rules("const a = <Sheet title={title} />;")).toEqual([]);
    expect(rules("const a = <div onClick={() => { const title = 1; run(title); }} />;")).toEqual([]);
    expect(rules("const a = <div data-x={{ title: 'a' }} />;")).toEqual([]);
  });

  it("flags imperative title and select creation", () => {
    expect(rules('el.setAttribute("title", "x");')).toEqual(["title-attribute"]);
    expect(rules('document.createElement("select");')).toEqual(["select"]);
  });

  it("ignores comments and generics", () => {
    expect(rules('// <select> is not allowed\n/* <input type="color" /> */ const a = 1;')).toEqual([]);
    expect(rules("const [a] = useState<string>(''); const b: Array<select> = [];")).toEqual([]);
    expect(blankComments("a // b\nc /* d\ne */ f")).toBe("a     \nc     \n     f");
  });

  it("reports the line and a fix", () => {
    const found = scanSourceForNativeControls('const a = 1;\nconst b = <button title="x" />;\n', "f.tsx");
    expect(found).toHaveLength(1);
    expect(found[0]).toMatchObject({ file: "f.tsx", line: 2, rule: "title-attribute" });
    expect(found[0]?.fix).toContain("Tooltip");
  });
});

describe("ui-kit itself", () => {
  const src = fileURLToPath(new URL("..", import.meta.url));

  it("contains no native control and no title attribute in component sources", () => {
    expect(findNativeControlViolations(src)).toEqual([]);
    expect(() => assertNoNativeControlsInSources(src)).not.toThrow();
  });

  it("the check really walks the sources (a planted violation is found)", () => {
    const planted = findNativeControlViolations(src, { skipFiles: [] });
    // With no file skipped, the scanner's own tests (which contain the patterns as strings) are scanned too.
    expect(planted.length).toBeGreaterThan(0);
  });
});
