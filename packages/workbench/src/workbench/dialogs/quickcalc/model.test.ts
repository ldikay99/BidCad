import { describe, expect, it } from "vitest";
import {
  expressionText,
  FUNCTIONS,
  HISTORY_LIMIT,
  KEYPAD,
  PICK_POINTS,
  pushHistory,
  unitsFromEngine,
  valueFromEngine,
  variables,
} from "./model.ts";

describe("values", () => {
  it("reads a number and a point as the engine answers them", () => {
    expect(valueFromEngine({ value: 12.5, message: "12.5" })).toEqual({
      text: "12.5",
      number: 12.5,
      point: null,
    });
    expect(valueFromEngine({ point: [3, 4], message: "3,4" })).toEqual({
      text: "3,4",
      number: null,
      point: [3, 4],
    });
    expect(valueFromEngine(null)).toEqual({ text: "", number: null, point: null });
  });

  it("writes a point into an expression in brackets and passes the last result as `ans`", () => {
    const point = valueFromEngine({ point: [3, 4], message: "3,4" });
    const number = valueFromEngine({ value: 7, message: "7" });
    expect(expressionText(point)).toBe("[3,4]");
    expect(expressionText(number)).toBe("7");
    expect(variables(null)).toEqual({});
    expect(variables(point)).toEqual({ ans: [3, 4] });
    expect(variables(number)).toEqual({ ans: 7 });
  });
});

describe("history", () => {
  it("keeps the newest first with growing ids, and at most the limit", () => {
    let history = pushHistory([], { expr: "1+1", text: "2" });
    history = pushHistory(history, { expr: "2*3", text: "6" });
    expect(history.map((h) => [h.id, h.expr])).toEqual([
      [2, "2*3"],
      [1, "1+1"],
    ]);
    for (let i = 0; i < HISTORY_LIMIT + 5; i += 1)
      history = pushHistory(history, { expr: String(i), text: "" });
    expect(history).toHaveLength(HISTORY_LIMIT);
  });
});

describe("the keypad and the functions", () => {
  it("has every digit and the operators the engine's grammar reads", () => {
    const inserted = KEYPAD.flat().flatMap((k) => (k.kind === "text" ? [k.insert] : []));
    for (const key of [
      "0",
      "1",
      "2",
      "3",
      "4",
      "5",
      "6",
      "7",
      "8",
      "9",
      "+",
      "-",
      "*",
      "/",
      "^",
      "(",
      ")",
      "pi",
      "ans",
    ]) {
      expect(inserted, key).toContain(key);
    }
    expect(KEYPAD.flat().filter((k) => k.kind === "equals")).toHaveLength(1);
  });

  it("lists the geometric functions `cal` knows", () => {
    const geometry = FUNCTIONS.find((g) => g.group === "geometry")?.names;
    expect(geometry).toEqual(["dist", "ang", "vec", "vec1", "ill", "plt", "pld", "rot"]);
  });

  it("asks for as many points as each pick needs", () => {
    expect(PICK_POINTS).toEqual({ point: 1, distance: 2, angle: 2, intersection: 4 });
  });
});

describe("units", () => {
  it("reads the unit lists by quantity", () => {
    const units = unitsFromEngine({
      units: {
        length: [{ id: "mm", symbol: "mm" }, { id: "in", symbol: "in" }, { symbol: "x" }],
        angle: [{ id: "deg", symbol: "°" }],
      },
    });
    expect(units.length).toEqual([
      { id: "mm", symbol: "mm" },
      { id: "in", symbol: "in" },
    ]);
    expect(units.angle).toEqual([{ id: "deg", symbol: "°" }]);
    expect(units.area).toEqual([]);
  });
});
