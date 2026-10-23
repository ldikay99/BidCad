import { describe, expect, it } from "vitest";
import {
  DEFAULT_TABLE,
  draftsFromStyles,
  headerCells,
  newStyleDraft,
  styleCalls,
  tableParams,
  tableStylesFromEngine,
  uniqueStyleName,
} from "./model.ts";

const STANDARD = { name: "Standard", textHeight: 2.5, margin: 1, title: true, header: true };

describe("tableStylesFromEngine", () => {
  it("reads the tablestyle answer", () => {
    const list = tableStylesFromEngine({
      current: "Parts",
      styles: [
        STANDARD,
        { name: "Parts", textHeight: 3, margin: 0.5, title: false, header: true },
        { textHeight: 1 },
      ],
    });
    expect(list.current).toBe("Parts");
    expect(list.styles.map((s) => s.name)).toEqual(["Standard", "Parts"]);
    expect(list.styles[1]).toMatchObject({ textHeight: 3, margin: 0.5, title: false });
  });

  it("falls back to what a new style starts with", () => {
    expect(tableStylesFromEngine(null)).toEqual({ current: "Standard", styles: [] });
  });
});

describe("styleCalls", () => {
  it("sends nothing for untouched styles", () => {
    const drafts = draftsFromStyles([STANDARD]);
    expect(styleCalls(drafts, "Standard", "Standard")).toEqual([]);
  });

  it("sends the changed fields of an edited style and the new styles whole", () => {
    const [standard] = draftsFromStyles([STANDARD]);
    if (standard === undefined) throw new Error("no draft");
    const added = newStyleDraft("new:1", "Style1", STANDARD);
    expect(
      styleCalls([{ ...standard, textHeight: 3.5, header: false }, added], "Standard", "Standard"),
    ).toEqual([
      { name: "Standard", current: false, textHeight: 3.5, header: false },
      { name: "Style1", current: false, textHeight: 2.5, margin: 1, title: true, header: true },
    ]);
  });

  it("makes the wanted style current last", () => {
    const added = newStyleDraft("new:1", "Style1", STANDARD);
    const drafts = [...draftsFromStyles([STANDARD]), added];
    expect(styleCalls(drafts, "Standard", "new:1").at(-1)).toEqual({ name: "Style1", current: true });
  });

  it("names new styles without clashes", () => {
    expect(uniqueStyleName([{ name: "Style1" }, { name: "style2" }])).toBe("Style3");
  });
});

describe("tableParams", () => {
  it("maps the dialog to TABLE and leaves the defaults to the engine", () => {
    expect(tableParams({ ...DEFAULT_TABLE, columns: 4, rows: 6 }, [10, 20])).toEqual({
      at: [10, 20],
      rows: 6,
      cols: 4,
    });
  });

  it("sends sizes, the title and the header cells padded to the columns", () => {
    expect(
      tableParams(
        {
          ...DEFAULT_TABLE,
          columns: 3,
          rows: 2,
          columnWidth: 4,
          rowHeight: 1.5,
          title: true,
          titleText: "Parts",
          header: true,
          headerText: "Id, Name",
        },
        [0, 0],
      ),
    ).toEqual({
      at: [0, 0],
      rows: 2,
      cols: 3,
      colWidth: 4,
      rowHeight: 1.5,
      title: "Parts",
      header: ["Id", "Name", ""],
    });
  });

  it("cuts a long header to the columns", () => {
    expect(headerCells("a,b,c,d", 2)).toEqual(["a", "b"]);
  });
});
