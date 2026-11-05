import { describe, expect, it } from "vitest";
import {
  constraintsOf,
  deleteParams,
  isDimensional,
  reportFromEngine,
  settingsFromEngine,
  settingsParams,
} from "./model.ts";

const SETTINGS = {
  infer: false,
  distanceTolerance: 0.05,
  angleTolerance: 1,
  autoTypes: ["Coincident", "Parallel", "Bogus"],
  barsVisible: true,
  dimsVisible: false,
  barTransparency: 50,
};

describe("settings", () => {
  it("reads the engine's settings, keeping only the types it knows", () => {
    expect(settingsFromEngine(SETTINGS)).toEqual({ ...SETTINGS, autoTypes: ["Coincident", "Parallel"] });
    expect(settingsFromEngine(null).distanceTolerance).toBe(0.05);
  });

  it("sends only what changed, and the types as a whole list", () => {
    const before = settingsFromEngine(SETTINGS);
    expect(settingsParams(before, { ...before })).toBeNull();
    expect(settingsParams(before, { ...before, infer: true, barTransparency: 20 })).toEqual({
      infer: true,
      barTransparency: 20,
    });
    expect(settingsParams(before, { ...before, autoTypes: ["Parallel", "Coincident"] })).toBeNull();
    expect(settingsParams(before, { ...before, autoTypes: ["Tangent"] })).toEqual({ autoTypes: ["Tangent"] });
  });
});

describe("the constraints of the drawing", () => {
  const report = reportFromEngine({
    constraints: [
      {
        id: 1,
        kind: "coincident",
        refs: [
          { handle: 10, sub: { kind: "end" } },
          { handle: 11, sub: { kind: "start" } },
        ],
      },
      {
        id: 2,
        kind: { distance: "aligned" },
        refs: [{ handle: 11 }, { handle: 11 }],
        name: "d1",
        expr: "20",
      },
      { id: 3, kind: "radius", refs: [{ handle: 255 }], name: "rad1", expr: "5" },
    ],
    dof: { message: "2 degrees of freedom remain" },
    satisfied: true,
  });

  it("reads each constraint with the handles it ties, as the upper-case hex the selection uses", () => {
    expect(report.constraints.map((c) => [c.id, c.kind, c.handles])).toEqual([
      [1, "coincident", ["A", "B"]],
      [2, "distance:aligned", ["B"]],
      [3, "radius", ["FF"]],
    ]);
    expect(report.freedom).toBe("2 degrees of freedom remain");
    expect(isDimensional("distance:aligned")).toBe(true);
    expect(isDimensional("coincident")).toBe(false);
  });

  it("keeps the constraints that touch the selection, or all of them", () => {
    expect(constraintsOf(report.constraints, ["ff"]).map((c) => c.id)).toEqual([3]);
    expect(constraintsOf(report.constraints, ["B"]).map((c) => c.id)).toEqual([1, 2]);
    expect(constraintsOf(report.constraints, null)).toHaveLength(3);
    expect(deleteParams([1, 3])).toEqual({ ids: [1, 3] });
  });
});
