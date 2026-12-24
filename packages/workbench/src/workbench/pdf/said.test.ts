// Every code the reader and the engine can send has a text of its own here. The lists below are the agreed
// ones; where the types of the codes are generated, theirs are walked too, so a new one without a text is red.
import { EngineError, PdfError, type PdfErrorCode } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import readerSource from "../../../../engine-client/src/pdf/reader.ts?raw";
import type { PdfDoubt, PdfSheet } from "./contract.ts";
import { doubtWords, errorWords, problemWords } from "./said.ts";
import { fakeSet } from "./testing.ts";

/** The strings of a union type, from its source. */
function union(source: string, name: string): string[] {
  const code = source.replace(/\/\*[\s\S]*?\*\/|\/\/.*$/gm, "");
  const body = new RegExp(`export type ${name} =([^;]*);`).exec(code)?.[1] ?? "";
  return [...body.matchAll(/"([^"]+)"/g)].map((m) => m[1] ?? "");
}

// Empty as long as the reader sends no codes: the window then shows its English sentences.
const GENERATED = import.meta.glob<string>("../../../../protocol/src/generated/Pdf*Code.ts", {
  query: "?raw",
  import: "default",
  eager: true,
});

/** The agreed codes and those of the generated type `name`, when there is one. */
function codesOf(name: string, agreed: string): string[] {
  const source = Object.entries(GENERATED).find(([path]) => path.endsWith(`/${name}.ts`))?.[1];
  return [...new Set([...agreed.split(" "), ...(source === undefined ? [] : union(source, name))])];
}

const DOUBTS =
  "scale-missing not-to-scale scale-differs letters-drawn letters-unreadable picture-unreadable pattern cut";
const PROBLEMS = "cut unreadable";
const REFUSALS =
  "pdf-no-sheet-to-import pdf-too-many-sheets pdf-picture-not-kept pdf-too-many-pictures pdf-scale-no-sheet pdf-scale-off-sheet pdf-scale-unknown-name pdf-scale-too-far";

const fill = (key: string, values: Record<string, unknown> = {}) =>
  key.replace(/\{(\w+)\}/g, (all, name: string) => String(values[name] ?? all));
const i18n = {
  t: (key: string, values?: Record<string, unknown>) => fill(key, values),
  tp: (key: string, n: number, values?: Record<string, unknown>) =>
    fill(key.split("|")[n === 1 ? 0 : 1] ?? key, { ...values, n }),
};

const ENGLISH = "The reader's own sentence.";
const VALUES = { view: "Floor plan", written: '1/4" = 1\'-0"', other: "1:100", of: "9", count: "4" };
const doubt = (code: string, values: Record<string, string> = VALUES) =>
  ({ sheet: 1, about: "scale", message: ENGLISH, handles: [], code, values }) as unknown as PdfDoubt;
const refusal = (reason: string | null) =>
  new EngineError(
    { code: "other", message: ENGLISH, command: "pdf.scale", ...(reason === null ? {} : { reason }) },
    null,
  );
const sheet = (problemCode: string) =>
  ({ ...fakeSet(1)[0], problem: ENGLISH, problemCode }) as unknown as PdfSheet;

describe("what the reader and the engine say", () => {
  it("has a text for every code of a doubt, with its values in it", () => {
    for (const code of codesOf("PdfDoubtCode", DOUBTS)) {
      const said = doubtWords(i18n, doubt(code));
      expect(said, code).not.toBe(ENGLISH);
      expect(said, code).not.toMatch(/\{\w+\}/);
    }
    expect(doubtWords(i18n, doubt("scale-differs"))).toBe(
      'Floor plan is written as 1/4" = 1\'-0", but 4 of its 9 dimensions say 1:100. Check a known length.',
    );
    // A view without a title has no `view`.
    expect(doubtWords(i18n, doubt("scale-missing", {}))).toContain("The sheet has no scale");
  });

  it("has a text for every code of a sheet's problem, of a refusal and of the reader's errors", () => {
    for (const code of codesOf("PdfProblemCode", PROBLEMS)) {
      expect(problemWords(i18n, sheet(code)), code).not.toBe(ENGLISH);
    }
    for (const code of codesOf("PdfRefusalCode", REFUSALS))
      expect(errorWords(i18n, refusal(code)), code).not.toBe(ENGLISH);
    const errors = union(readerSource, "PdfErrorCode") as PdfErrorCode[];
    expect(errors.length).toBeGreaterThan(9);
    for (const code of errors) {
      expect(errorWords(i18n, new PdfError(code, ENGLISH)), code).not.toBe(ENGLISH);
    }
  });

  it("shows the English sentence for a code it does not know, or without one", () => {
    expect(doubtWords(i18n, doubt("something-new"))).toBe(ENGLISH);
    expect(doubtWords(i18n, doubt("letters-drawn", {}))).toBe(ENGLISH);
    expect(errorWords(i18n, refusal("pdf-something-new"))).toBe(ENGLISH);
    expect(errorWords(i18n, refusal(null))).toBe(ENGLISH);
    expect(errorWords(i18n, new Error(ENGLISH))).toBe(ENGLISH);
    expect(problemWords(i18n, sheet("something-new"))).toBe(ENGLISH);
  });
});
