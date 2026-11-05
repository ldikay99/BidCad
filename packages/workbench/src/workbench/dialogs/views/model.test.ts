import { describe, expect, it } from "vitest";
import {
  ARRANGEMENTS,
  arrangementRects,
  configsFromEngine,
  hasView,
  validViewName,
  viewsFromEngine,
  windowParams,
} from "./model.ts";

describe("views", () => {
  const rows = viewsFromEngine({
    views: [
      { name: "North", space: "Model", center: [5, 6], height: 10, width: 20, layerSnapshot: true },
      { name: "Sheet", space: "Layout1", center: [0, 0], height: 1, width: 2 },
      { space: "Model" },
    ],
  });

  it("reads the list of the `view` command", () => {
    expect(rows).toEqual([
      { name: "North", space: "Model", center: [5, 6], height: 10, width: 20, layerSnapshot: true },
      { name: "Sheet", space: "Layout1", center: [0, 0], height: 1, width: 2, layerSnapshot: false },
    ]);
    expect(viewsFromEngine(null)).toEqual([]);
  });

  it("finds a view by name in any case, so Save can say it replaces", () => {
    expect(hasView(rows, " north ")).toBe(true);
    expect(hasView(rows, "south")).toBe(false);
  });

  it("accepts the names the engine accepts", () => {
    for (const ok of ["North", "Plan view 2", "a".repeat(255)]) expect(validViewName(ok), ok).toBe(true);
    for (const bad of ["", "  ", "*Active", "a/b", "a,b", 'q"q', "a=b", "a".repeat(256)]) {
      expect(validViewName(bad), bad).toBe(false);
    }
  });

  it("builds the window call with the two corners", () => {
    expect(windowParams(" N ", true, [1, 2], [3, 4])).toEqual({
      option: "window",
      name: "N",
      p1: [1, 2],
      p2: [3, 4],
      layerSnapshot: true,
    });
  });
});

describe("viewport arrangements", () => {
  it("reads the saved configurations", () => {
    expect(configsFromEngine({ configurations: [{ name: "Quad", viewports: 4 }, { viewports: 1 }] })).toEqual(
      [{ name: "Quad", viewports: 4 }],
    );
  });

  it("draws as many tiles as the arrangement makes, each inside the box", () => {
    const counts: Record<string, number> = { single: 1, two: 2, three: 3, four: 4 };
    for (const a of ARRANGEMENTS) {
      const rects = arrangementRects(a.id);
      expect(rects.length, a.id).toBe(counts[a.id.split("-")[0] as string]);
      for (const [x0, y0, x1, y1] of rects) {
        expect(x0).toBeGreaterThanOrEqual(0);
        expect(y0).toBeGreaterThanOrEqual(0);
        expect(x1).toBeLessThanOrEqual(1);
        expect(y1).toBeLessThanOrEqual(1);
      }
    }
  });
});
