import { describe, expect, it } from "vitest";
import {
  bringToFront,
  type Choice,
  filterSheets,
  markAll,
  markDrawings,
  markNone,
  markRange,
  startChoice,
  toggle,
} from "./choice.ts";
import { fakeSet } from "./testing.ts";

const sorted = (choice: Choice) => [...choice.marked].sort((a, b) => a - b);
const ALL = [1, 2, 3, 4, 5, 6];
const SHEETS = new Map(
  fakeSet(6, (n) => ({
    kind: (["lines", "mixed", "text", "picture", "empty", "lines"] as const)[n - 1] ?? "lines",
  })).map((s) => [s.sheet, s]),
);

describe("the choice of sheets", () => {
  it("marks nothing at the start, and the only sheet of a file with one", () => {
    expect(sorted(startChoice(6))).toEqual([]);
    expect(sorted(startChoice(1))).toEqual([1]);
  });

  it("toggles one sheet and brings it to the front", () => {
    let c = toggle(startChoice(6), 3);
    expect([sorted(c), c.front]).toEqual([[3], 3]);
    c = toggle(c, 3);
    expect(sorted(c)).toEqual([]);
  });

  it("marks a range from the anchor, and shrinks it again without losing what was marked before", () => {
    let c = toggle(startChoice(6), 6);
    c = bringToFront(c, 2);
    c = markRange(c, 5, ALL);
    expect([sorted(c), c.front]).toEqual([[2, 3, 4, 5, 6], 5]);
    c = markRange(c, 3, ALL);
    expect(sorted(c)).toEqual([2, 3, 6]);
    c = markRange(c, 1, ALL);
    expect(sorted(c)).toEqual([1, 2, 6]);
  });

  it("makes a range of what is shown only", () => {
    const c = markRange(bringToFront(startChoice(6), 1), 6, [1, 4, 6]);
    expect(sorted(c)).toEqual([1, 4, 6]);
  });

  it("marks all or none of what is shown, leaving the rest", () => {
    let c = toggle(startChoice(6), 6);
    c = markAll(c, [1, 2]);
    expect(sorted(c)).toEqual([1, 2, 6]);
    c = markNone(c, [1, 6]);
    expect(sorted(c)).toEqual([2]);
  });

  it("marks only the drawings: lines and mixed, not notes, scans or empty sheets", () => {
    const c = markDrawings(markAll(startChoice(6), ALL), ALL, SHEETS);
    expect(sorted(c)).toEqual([1, 2, 6]);
  });
});

describe("the filter", () => {
  const sheets = new Map(
    fakeSet(20, (n) => (n === 9 ? { number: "A-101", title: "FURNISHED FLOOR PLAN" } : {})).map((s) => [
      s.sheet,
      s,
    ]),
  );

  it("finds a number however it is typed, a title, or a page", () => {
    expect(filterSheets(20, sheets, "a101")).toContain(9);
    expect(filterSheets(20, sheets, "A-101")).toContain(9);
    expect(filterSheets(20, sheets, "furnished floor")).toEqual([9]);
    expect(filterSheets(20, sheets, "12")).toContain(12);
    expect(filterSheets(20, sheets, "nothing like it")).toEqual([]);
    expect(filterSheets(20, sheets, "  ")).toHaveLength(20);
  });

  it("finds a sheet that is not read yet by its page only", () => {
    expect(filterSheets(3, new Map(), "2")).toEqual([2]);
    expect(filterSheets(3, new Map(), "plan")).toEqual([]);
  });
});
