import { describe, expect, it } from "vitest";
import { draftsFromStyles, newStyleDraft, styleCalls, styleListFromEngine, textStyleNames } from "./model.ts";

const STANDARD = {
  name: "Standard",
  arrowSize: 2.5,
  textHeight: 2.5,
  landingGap: 0.625,
  dogleg: 5,
  textStyle: "Standard",
  annotative: false,
};

describe("styleListFromEngine", () => {
  it("reads the mleaderstyle answer", () => {
    const list = styleListFromEngine({ current: "Standard", styles: [STANDARD, { name: "" }] });
    expect(list.styles).toEqual([STANDARD]);
    expect(list.current).toBe("Standard");
  });

  it("starts missing fields like a new style", () => {
    expect(styleListFromEngine({ styles: [{ name: "X" }] }).styles[0]).toEqual({
      name: "X",
      arrowSize: 0.18,
      textHeight: 0.18,
      landingGap: 0.09,
      dogleg: 0.36,
      textStyle: "Standard",
      annotative: false,
    });
  });

  it("lists the text styles", () => {
    expect(textStyleNames({ styles: [{ name: "Standard" }, { name: "Notes" }, {}] })).toEqual([
      "Standard",
      "Notes",
    ]);
  });
});

describe("styleCalls", () => {
  it("sends only what changed, never making an edited style current", () => {
    const [standard] = draftsFromStyles([STANDARD]);
    if (standard === undefined) throw new Error("no draft");
    expect(styleCalls([{ ...standard, arrowSize: 3, annotative: true }], "Standard", "Standard")).toEqual([
      { name: "Standard", current: false, arrowSize: 3, annotative: true },
    ]);
  });

  it("sends a new style whole and then makes it current", () => {
    const drafts = [...draftsFromStyles([STANDARD]), newStyleDraft("new:1", "Style1", STANDARD)];
    expect(styleCalls(drafts, "Standard", "new:1")).toEqual([
      {
        name: "Style1",
        current: false,
        arrowSize: 2.5,
        textHeight: 2.5,
        landingGap: 0.625,
        dogleg: 5,
        textStyle: "Standard",
        annotative: false,
      },
      { name: "Style1", current: true },
    ]);
  });
});
