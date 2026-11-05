import { describe, expect, it } from "vitest";
import {
  type EditRow,
  editRows,
  formatValue,
  newRow,
  type ParameterRow,
  parameterCalls,
  rowProblems,
  rowsFromEngine,
  validParameterName,
} from "./model.ts";

const ANSWER = {
  parameters: [
    {
      name: "d1",
      expr: "width/2",
      value: 5,
      error: null,
      kind: "dimensional",
      constraint: 1,
      description: "Aligned",
    },
    {
      name: "width",
      expr: "10",
      value: 10,
      error: null,
      kind: "user",
      constraint: null,
      description: "Plate width",
    },
    {
      name: "bad",
      expr: "nope",
      value: null,
      error: "unknown name",
      kind: "user",
      constraint: null,
      description: "",
    },
    { expr: "1" },
  ],
  message: "ignored",
};

describe("rowsFromEngine", () => {
  it("reads the rows of a `parameters` answer without throwing on a bad one", () => {
    const rows = rowsFromEngine(ANSWER);
    expect(rows.slice(0, 3)).toEqual([
      { name: "d1", expr: "width/2", value: 5, error: null, kind: "dimensional", description: "Aligned" },
      { name: "width", expr: "10", value: 10, error: null, kind: "user", description: "Plate width" },
      { name: "bad", expr: "nope", value: null, error: "unknown name", kind: "user", description: "" },
    ]);
    expect(rowsFromEngine(null)).toEqual([]);
  });
});

describe("names", () => {
  it("follows the engine's rule: a letter or _, then letters, digits, _; not pi; at most 64", () => {
    for (const ok of ["w", "_x1", "Width_2"]) expect(validParameterName(ok), ok).toBe(true);
    for (const bad of ["", "1a", "a b", "a-b", "pi", "PI", "a".repeat(65)]) {
      expect(validParameterName(bad), bad).toBe(false);
    }
  });

  it("flags a bad name, a duplicate and an empty expression, and ignores deleted rows", () => {
    const rows: EditRow[] = [
      { ...newRow(0), name: "a", expr: "1" },
      { ...newRow(1), name: "a", expr: "2" },
      { ...newRow(2), name: "1x", expr: "2" },
      { ...newRow(3), name: "ok", expr: "  " },
      { ...newRow(4), name: "gone", expr: "", removed: true },
    ];
    const problems = rowProblems(rows);
    expect(problems.get(0)).toBeUndefined();
    expect(problems.get(1)).toBe("duplicate");
    expect(problems.get(2)).toBe("name");
    expect(problems.get(3)).toBe("expression");
    expect(problems.has(4)).toBe(false);
  });
});

describe("parameterCalls", () => {
  const initial: ParameterRow[] = rowsFromEngine(ANSWER).slice(0, 2);
  const edit = (patch: (rows: EditRow[]) => void): EditRow[] => {
    const rows = editRows(initial);
    patch(rows);
    return rows;
  };

  it("is empty when nothing changed", () => {
    expect(parameterCalls(initial, editRows(initial))).toEqual([]);
  });

  it("sets a changed expression of either kind, and a user parameter's note", () => {
    const rows = edit((r) => {
      Object.assign(r[0] as EditRow, { expr: "width/4" });
      Object.assign(r[1] as EditRow, { description: "Width" });
    });
    expect(parameterCalls(initial, rows)).toEqual([
      { id: "parameters", params: { name: "d1", expr: "width/4" } },
      { id: "parameters", params: { name: "width", expr: "10", description: "Width" } },
    ]);
  });

  it("renames first, then sets under the new name, then deletes", () => {
    const rows = edit((r) => {
      Object.assign(r[1] as EditRow, { name: "w", expr: "12" });
      r.push({ ...newRow(9), name: "depth", expr: "w*2", description: "Depth" });
    });
    rows.push({ ...rows[0], removed: true } as EditRow);
    expect(parameterCalls(initial, rows)).toEqual([
      { id: "parameters", params: { name: "width", rename: "w" } },
      { id: "parameters", params: { name: "w", expr: "12", description: "Plate width" } },
      { id: "parameters", params: { name: "depth", expr: "w*2", description: "Depth" } },
    ]);
  });

  it("deletes a removed user parameter but never a dimensional one", () => {
    const rows = edit((r) => {
      Object.assign(r[0] as EditRow, { removed: true });
      Object.assign(r[1] as EditRow, { removed: true });
    });
    expect(parameterCalls(initial, rows)).toEqual([{ id: "parameters", params: { delete: "width" } }]);
  });

  it("does not send a row that was added and removed again", () => {
    const rows = edit((r) => r.push({ ...newRow(5), name: "tmp", expr: "1", removed: true }));
    expect(parameterCalls(initial, rows)).toEqual([]);
  });
});

describe("formatValue", () => {
  it("drops trailing zeros and keeps tiny and huge values readable", () => {
    expect(formatValue(5)).toBe("5");
    expect(formatValue(100)).toBe("100");
    expect(formatValue(12.5)).toBe("12.5");
    expect(formatValue(0)).toBe("0");
    expect(formatValue(1 / 3)).toBe("0.3333333333");
    expect(formatValue(1e-9)).toBe("1e-9");
    expect(formatValue(1e20)).toBe("1e+20");
  });
});
