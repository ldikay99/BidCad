import { describe, expect, it } from "vitest";
import {
  indexOfStyle,
  parseIndex,
  parseLayoutTables,
  parseMode,
  parseScreening,
  parseTable,
  parseTables,
  parseWarnings,
  penOfIndex,
  setParams,
  stem,
  validStyleName,
  validTableName,
} from "./model.ts";

describe("layouts, the mode and index colours", () => {
  it("reads which table each layout plots with and the drawing's mode", () => {
    const answer = {
      mode: "named",
      layouts: [
        { name: "Layout1", plotStyleTable: "pens.stb", displayPlotStyles: true },
        { name: "Layout2" },
        { plotStyleTable: "x.ctb" },
      ],
    };
    expect(parseMode(answer)).toBe("named");
    expect(parseMode({})).toBe("colorDependent");
    expect(parseLayoutTables(answer)).toEqual([
      { layout: "Layout1", table: "pens.stb" },
      { layout: "Layout2", table: "None" },
    ]);
    expect(parseLayoutTables(undefined)).toEqual([]);
  });

  it("collects the warnings of an answer", () => {
    expect(parseWarnings({ warnings: ["a", 3, ""] })).toEqual(["a"]);
    expect(parseWarnings({})).toEqual([]);
  });

  it("finds the pen of an index colour, and refuses an index that is not one", () => {
    const rows = parseTable({ styles: [{ name: "Color_1" }, { name: "Color_12" }, { name: "Wall" }] }).rows;
    expect(penOfIndex(rows, 12)?.name).toBe("Color_12");
    expect(penOfIndex(rows, 2)).toBeUndefined();
    expect(parseIndex(" 255 ")).toBe(255);
    for (const bad of ["", "0", "256", "1.5", "-3", "abc", "1e2"]) expect(parseIndex(bad)).toBeNull();
  });
});

describe("plot style tables", () => {
  it("lists the tables the engine knows", () => {
    const tables = parseTables({
      tables: [
        {
          name: "monochrome.ctb",
          description: "All black",
          kind: "colorDependent",
          styles: 255,
          inDrawing: false,
          builtin: true,
        },
        { name: "pens.stb", description: "", kind: "named", styles: 2, inDrawing: true, builtin: false },
        { description: "no name" },
      ],
    });
    expect(tables.map((t) => [t.name, t.kind, t.builtin, t.inDrawing])).toEqual([
      ["monochrome.ctb", "colorDependent", true, false],
      ["pens.stb", "named", false, true],
    ]);
  });

  it("reads a table's pens: colour, lineweight in millimetres, screening and styles", () => {
    const table = parseTable({
      name: "pens.stb",
      kind: "named",
      inDrawing: true,
      styles: [
        { name: "Normal" },
        {
          name: "Wall",
          color: "#ff0000",
          lineweight: 35,
          screening: 50,
          end: "round",
          join: "bevel",
          fill: "solid",
          grayscale: true,
          linetype: "DASHED",
        },
        { name: "", color: "#000000" },
      ],
    });
    expect(table.rows).toHaveLength(2);
    expect(table.rows[0]).toMatchObject({
      name: "Normal",
      color: null,
      lineweight: null,
      screening: 100,
      end: "object",
    });
    expect(table.rows[1]).toMatchObject({
      name: "Wall",
      color: "#FF0000",
      lineweight: 0.35,
      screening: 50,
      end: "round",
      join: "bevel",
      fill: "solid",
      grayscale: true,
      linetype: "DASHED",
    });
  });

  it("ignores values the engine would never send", () => {
    const table = parseTable({
      name: "x.ctb",
      styles: [{ name: "Color_1", color: "red", end: "wavy", screening: 900 }],
    });
    expect(table.rows[0]).toMatchObject({ color: null, end: "object", screening: 100 });
  });

  it("builds the stylesmanager call for one pen", () => {
    expect(setParams("pens.stb", "Wall", { color: "#00FF00", lineweight: 0.5, end: "butt" })).toEqual({
      action: "set",
      name: "pens.stb",
      style: { name: "Wall", color: "#00FF00", lineweight: 0.5, end: "butt" },
    });
    // The object's own values go as null.
    expect(setParams("a.ctb", "Color_1", { color: null, linetype: null, lineweight: null }).style).toEqual({
      name: "Color_1",
      color: null,
      linetype: null,
      lineweight: null,
    });
  });

  it("knows which index colour a pen applies to", () => {
    expect(indexOfStyle({ name: "Color_12" } as never)).toBe(12);
    expect(indexOfStyle({ name: "Color_300" } as never)).toBeNull();
    expect(indexOfStyle({ name: "Normal" } as never)).toBeNull();
  });

  it("checks what a person types", () => {
    expect(parseScreening("50")).toBe(50);
    expect(parseScreening("12,6")).toBe(13);
    expect(parseScreening("101")).toBeNull();
    expect(parseScreening("")).toBeNull();
    expect(stem("Pens.STB")).toBe("Pens");
    const tables = parseTables({ tables: [{ name: "pens.stb" }] });
    expect(validTableName("pens", tables)).toBe(false);
    expect(validTableName("Draft", tables)).toBe(true);
    expect(validTableName("a/b", tables)).toBe(false);
    expect(validTableName("  ", tables)).toBe(false);
    const rows = parseTable({ styles: [{ name: "Normal" }] }).rows;
    expect(validStyleName("normal", rows)).toBe(false);
    expect(validStyleName("Wall", rows)).toBe(true);
  });
});
