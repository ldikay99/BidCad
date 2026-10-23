import { describe, expect, it } from "vitest";
import { DEFAULT_QUICK_SELECT, infoFromEngine, infoParams, isComplete, quickSelectParams } from "./model.ts";

describe("infoFromEngine", () => {
  it("reads the types with counts and the properties", () => {
    expect(
      infoFromEngine({
        count: 5,
        types: [{ type: "Circle", count: 3 }, { type: "Line", count: 2 }, { count: 1 }],
        properties: ["layer", "radius", 7, ""],
        operators: ["="],
      }),
    ).toEqual({
      count: 5,
      types: [
        { type: "Circle", count: 3 },
        { type: "Line", count: 2 },
      ],
      properties: ["layer", "radius"],
    });
    expect(infoFromEngine(null)).toEqual({ count: 0, types: [], properties: [] });
  });
});

describe("quickSelectParams", () => {
  it("selects every object of a type with no property filter", () => {
    expect(quickSelectParams({ ...DEFAULT_QUICK_SELECT, type: "Circle" })).toEqual({
      applyTo: "drawing",
      mode: "new",
      type: "Circle",
    });
  });

  it("maps a property filter", () => {
    expect(
      quickSelectParams({
        ...DEFAULT_QUICK_SELECT,
        applyTo: "selection",
        type: "Circle",
        property: "radius",
        operator: ">",
        value: "5",
      }),
    ).toEqual({
      applyTo: "selection",
      mode: "new",
      type: "Circle",
      property: "radius",
      operator: ">",
      value: "5",
    });
  });

  it("maps exclude and append, and a wildcard with no text matches everything", () => {
    expect(quickSelectParams({ ...DEFAULT_QUICK_SELECT, mode: "exclude", append: true }).mode).toBe(
      "exclude",
    );
    expect(quickSelectParams({ ...DEFAULT_QUICK_SELECT, append: true }).mode).toBe("append");
    expect(quickSelectParams({ ...DEFAULT_QUICK_SELECT, property: "layer", operator: "*" }).value).toBe("*");
  });

  it("is complete without a property, or with a value (a wildcard needs none)", () => {
    expect(isComplete(DEFAULT_QUICK_SELECT)).toBe(true);
    expect(isComplete({ ...DEFAULT_QUICK_SELECT, property: "layer" })).toBe(false);
    expect(isComplete({ ...DEFAULT_QUICK_SELECT, property: "layer", value: " A " })).toBe(true);
    expect(isComplete({ ...DEFAULT_QUICK_SELECT, property: "layer", operator: "*" })).toBe(true);
  });

  it("asks qselect.info for the scope and the type", () => {
    expect(infoParams("drawing", "")).toEqual({ applyTo: "drawing" });
    expect(infoParams("selection", "Line")).toEqual({ applyTo: "selection", type: "Line" });
  });
});
