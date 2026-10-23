import { describe, expect, it } from "vitest";
import {
  draftsFromStyles,
  fontChoices,
  fontListFromEngine,
  fontOptions,
  newStyleDraft,
  type StyleDraft,
  styleOperations,
  stylesFromEngine,
  type TextStyleInfo,
  uniqueStyleName,
} from "./model.ts";

const STANDARD: TextStyleInfo = {
  name: "Standard",
  font: "BidCad Stroke",
  bigFont: "",
  height: 0,
  widthFactor: 1,
  oblique: 0,
  backwards: false,
  upsideDown: false,
  vertical: false,
  annotative: false,
};

describe("stylesFromEngine", () => {
  it("reads the style.list answer", () => {
    const list = stylesFromEngine({
      current: "Notes",
      styles: [
        { name: "Standard", font: "BidCad Stroke", height: 0, widthFactor: 1, oblique: 0 },
        { name: "Notes", font: "Arial", height: 2.5, widthFactor: 0.8, oblique: 15, backwards: true },
        { font: "no name" },
      ],
    });
    expect(list.current).toBe("Notes");
    expect(list.styles.map((s) => s.name)).toEqual(["Standard", "Notes"]);
    expect(list.styles[1]).toMatchObject({
      font: "Arial",
      height: 2.5,
      widthFactor: 0.8,
      oblique: 15,
      backwards: true,
    });
  });

  it("survives an odd answer", () => {
    expect(stylesFromEngine(null)).toEqual({ current: "Standard", styles: [] });
    expect(stylesFromEngine({ styles: "x" })).toEqual({ current: "Standard", styles: [] });
  });
});

describe("styleOperations", () => {
  const drafts = (): StyleDraft[] =>
    draftsFromStyles([STANDARD, { ...STANDARD, name: "Notes", font: "Arial" }]);

  it("does nothing when nothing changed", () => {
    expect(styleOperations(drafts(), "Standard", "Standard")).toEqual([]);
  });

  it("sends only the changed fields and never makes the edited style current", () => {
    const edited = drafts().map((d) => (d.name === "Notes" ? { ...d, height: 3, oblique: 12 } : d));
    expect(styleOperations(edited, "Standard", "Standard")).toEqual([
      { id: "style", params: { name: "Notes", current: false, height: 3, oblique: 12 } },
    ]);
  });

  it("renames before editing, using the new name", () => {
    const edited = drafts().map((d) => (d.name === "Notes" ? { ...d, name: "Titles", height: 5 } : d));
    expect(styleOperations(edited, "Standard", "Standard")).toEqual([
      { id: "style.rename", params: { from: "Notes", to: "Titles" } },
      { id: "style", params: { name: "Titles", current: false, height: 5 } },
    ]);
  });

  it("creates a new style with all its fields and makes it current afterwards", () => {
    const all = [...drafts(), newStyleDraft("new:1", "Style1", STANDARD)];
    const ops = styleOperations(all, "Standard", "new:1");
    expect(ops.map((o) => o.id)).toEqual(["style", "style.current"]);
    expect(ops[0]?.params).toMatchObject({
      name: "Style1",
      current: false,
      font: "BidCad Stroke",
      widthFactor: 1,
    });
    expect(ops[1]?.params).toEqual({ name: "Style1" });
  });

  it("makes another style current before deleting the current one", () => {
    const edited = drafts().map((d) => (d.name === "Standard" ? d : { ...d, deleted: true }));
    expect(styleOperations(edited, "Notes", "Standard").map((o) => o.id)).toEqual([
      "style.current",
      "style.delete",
    ]);
  });
});

describe("helpers", () => {
  it("lists each font once, ignoring case", () => {
    expect(
      fontChoices([
        STANDARD,
        { ...STANDARD, name: "A", font: "arial" },
        { ...STANDARD, name: "B", font: "Arial" },
      ]),
    ).toEqual(["BidCad Stroke", "arial"]);
  });

  it("offers the fonts the engine lists, then those the drawing uses, each once", () => {
    const list = fontListFromEngine({
      stroke: "BidCad Stroke",
      registered: ["Sample Sans", "sample sans", "Sample Serif"],
      system: ["sample-mono.ttf", ""],
      message: "Fonts: BidCad Stroke, 3 registered, 1 installed.",
    });
    expect(list).toEqual({
      stroke: "BidCad Stroke",
      registered: ["Sample Sans", "sample sans", "Sample Serif"],
      system: ["sample-mono.ttf"],
    });
    expect(
      fontOptions(list, [
        STANDARD,
        { ...STANDARD, name: "A", font: "sample serif" },
        { ...STANDARD, name: "B", font: "Old Face" },
      ]),
    ).toEqual([
      { name: "BidCad Stroke", group: "stroke" },
      { name: "Sample Sans", group: "registered" },
      { name: "Sample Serif", group: "registered" },
      { name: "sample-mono.ttf", group: "system" },
      { name: "Old Face", group: "drawing" },
    ]);
  });

  it("still offers the drawing's fonts when the engine could not list any", () => {
    expect(fontOptions(null, [STANDARD])).toEqual([{ name: "BidCad Stroke", group: "drawing" }]);
    expect(fontListFromEngine("nonsense")).toEqual({ stroke: "", registered: [], system: [] });
  });

  it("names new styles after the first free StyleN", () => {
    expect(uniqueStyleName([{ name: "Style1" }, { name: "style2" }])).toBe("Style3");
  });
});
