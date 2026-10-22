import { describe, expect, it } from "vitest";
import {
  allFields,
  arrowheadOf,
  changedFields,
  EDITABLE_FIELDS,
  fieldParam,
  fieldsFromEngine,
  saveParams,
  styleNamesFromEngine,
  toleranceFields,
  toleranceMethod,
} from "./model.ts";

const STYLE = {
  name: "Standard",
  textHeight: 0.18,
  arrowSize: 0.18,
  dimLineColor: { kind: "byBlock" },
  textColor: { kind: "index", value: 7 },
  decimals: 4,
  tolerance: false,
  limits: false,
  tolPlus: 0,
  tolMinus: 0,
  arrowBlock: "",
  arrowBlock1: "",
  arrowBlock2: "",
};

describe("reading", () => {
  it("takes the style object and the names from the dimstyle.list answers", () => {
    expect(fieldsFromEngine({ current: "A", style: STYLE, styles: ["A"] })).toEqual(STYLE);
    expect(fieldsFromEngine(null)).toEqual({});
    expect(styleNamesFromEngine({ current: "ISO-25", styles: ["Standard", "ISO-25", 7] })).toEqual({
      current: "ISO-25",
      names: ["Standard", "ISO-25"],
    });
  });
});

describe("changedFields", () => {
  it("sends only editable fields that differ", () => {
    const edited = { ...STYLE, textHeight: 0.25, decimals: 2, name: "Other" };
    expect(changedFields(STYLE, edited)).toEqual({ textHeight: 0.25, decimals: 2 });
  });

  it("turns colours into what the engine parses", () => {
    expect(fieldParam({ kind: "byBlock" })).toBe("ByBlock");
    expect(fieldParam({ kind: "byLayer" })).toBe("ByLayer");
    expect(fieldParam({ kind: "index", value: 3 })).toBe(3);
    expect(fieldParam({ kind: "rgb", value: "#112233" })).toBe("#112233");
    const edited = { ...STYLE, dimLineColor: { kind: "index", value: 1 } };
    expect(changedFields(STYLE, edited)).toEqual({ dimLineColor: 1 });
  });

  it("finds nothing to send for an untouched style", () => {
    expect(changedFields(STYLE, { ...STYLE })).toEqual({});
  });
});

describe("saving", () => {
  it("never makes the saved style current and sends every editable field of a new one", () => {
    expect(saveParams("Notes", { textHeight: 2 })).toEqual({ name: "Notes", current: false, textHeight: 2 });
    const all = allFields(STYLE);
    expect(all.textHeight).toBe(0.18);
    expect(all.dimLineColor).toBe("ByBlock");
    expect("name" in all).toBe(false);
  });

  it("lists each editable field once", () => {
    expect(new Set(EDITABLE_FIELDS).size).toBe(EDITABLE_FIELDS.length);
  });
});

describe("tolerances", () => {
  it("reads the two flags as one method", () => {
    expect(toleranceMethod({ tolerance: false, limits: false })).toBe("none");
    expect(toleranceMethod({ tolerance: true, tolPlus: 0.1, tolMinus: 0.1 })).toBe("symmetrical");
    expect(toleranceMethod({ tolerance: true, tolPlus: 0.2, tolMinus: 0.1 })).toBe("deviation");
    expect(toleranceMethod({ limits: true, tolerance: true })).toBe("limits");
  });

  it("sets the flags a method needs", () => {
    expect(toleranceFields("none", {})).toEqual({ tolerance: false, limits: false });
    expect(toleranceFields("limits", {})).toEqual({ tolerance: false, limits: true });
    expect(toleranceFields("symmetrical", { tolPlus: 0.5, tolMinus: 0.1 })).toEqual({
      tolerance: true,
      limits: false,
      tolPlus: 0.5,
      tolMinus: 0.5,
    });
  });
});

describe("arrowheads", () => {
  it("shows the end's own block, else the style's, else the closed filled head", () => {
    expect(arrowheadOf({ arrowBlock: "", arrowBlock1: "", arrowBlock2: "" }, "arrowBlock1")).toBe(
      "_CLOSEDFILLED",
    );
    expect(arrowheadOf({ arrowBlock: "_DOT", arrowBlock1: "", arrowBlock2: "" }, "arrowBlock2")).toBe("_DOT");
    expect(arrowheadOf({ arrowBlock: "_DOT", arrowBlock1: "_OPEN", arrowBlock2: "" }, "arrowBlock1")).toBe(
      "_OPEN",
    );
    expect(arrowheadOf({ arrowBlock: "archtick" }, "arrowBlock1")).toBe("_ARCHTICK");
    expect(arrowheadOf({ arrowBlock: "mystery" }, "arrowBlock1")).toBe("_CLOSEDFILLED");
  });
});
