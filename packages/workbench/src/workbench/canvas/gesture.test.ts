import { describe, expect, it } from "vitest";
import {
  CLICK_SLOP,
  classifyDrag,
  LASSO_MAX_POINTS,
  lassoIsCrossing,
  SelectionGesture,
  signedArea2,
} from "./gesture.ts";

const at = (x: number, y: number, t = 0) => ({ x, y, t });

describe("selection gesture classification", () => {
  it("keeps a press that did not move a click", () => {
    expect(classifyDrag(at(100, 100), at(100 + CLICK_SLOP, 100, 900), false)).toBe("click");
    expect(classifyDrag(at(100, 100), at(100, 100 - CLICK_SLOP, 900), true)).toBe("click");
  });

  it("drags to the right as a window and to the left as a crossing", () => {
    expect(classifyDrag(at(100, 100), at(200, 150, 50), false)).toBe("window");
    expect(classifyDrag(at(100, 100), at(20, 150, 50), false)).toBe("crossing");
    // Straight up or down counts as a window (not to the left).
    expect(classifyDrag(at(100, 100), at(100, 10, 50), false)).toBe("window");
  });

  it("makes a lasso of a press held still before the drag, whatever the direction", () => {
    expect(classifyDrag(at(100, 100), at(200, 150), true)).toBe("lasso");
    expect(classifyDrag(at(100, 100), at(20, 150), true)).toBe("lasso");
  });

  it("tells clockwise lassos (window) from counter-clockwise ones (crossing) on screen", () => {
    // Screen y grows downwards: right, down, left is clockwise as seen.
    const clockwise = [at(0, 0), at(100, 0), at(100, 100), at(0, 100)];
    expect(signedArea2(clockwise)).toBeGreaterThan(0);
    expect(lassoIsCrossing(clockwise)).toBe(false);
    expect(lassoIsCrossing([...clockwise].reverse())).toBe(true);
    // A path with no area follows its first horizontal move.
    expect(lassoIsCrossing([at(0, 0), at(-50, 0), at(-100, 0)])).toBe(true);
    expect(lassoIsCrossing([at(0, 0), at(50, 0), at(100, 0)])).toBe(false);
    expect(lassoIsCrossing([])).toBe(false);
  });
});

describe("SelectionGesture", () => {
  it("leaves windows to the engine (no lasso steps)", () => {
    const g = new SelectionGesture();
    g.down(at(10, 10));
    expect(g.move(at(12, 11))).toEqual({ kind: "none" });
    expect(g.move(at(80, 60))).toEqual({ kind: "none" });
    expect(g.kind).toBe("window");
    // The hold timer firing after the drag began changes nothing.
    g.hold();
    expect(g.move(at(120, 90))).toEqual({ kind: "none" });
    expect(g.up(at(90, 70))).toEqual({ kind: "none" });
    expect(g.pressed).toBe(false);
  });

  it("keeps a quick drag a window however late its moves arrive", () => {
    const g = new SelectionGesture();
    g.down(at(10, 10, 0));
    // Time stamps say a second passed (a busy machine), but the press never rested: a window.
    expect(g.move(at(80, 60, 1000))).toEqual({ kind: "none" });
    expect(g.kind).toBe("window");
  });

  it("collects a lasso path after a held press and ends it with its direction", () => {
    const g = new SelectionGesture();
    g.down(at(0, 0));
    // Small jitter while held does not break the hold.
    expect(g.move(at(1, 1))).toEqual({ kind: "none" });
    g.hold();
    const start = g.move(at(50, 0));
    expect(start).toEqual({
      kind: "lassoStart",
      points: [
        { x: 0, y: 0 },
        { x: 50, y: 0 },
      ],
    });
    // Points closer than the step are skipped.
    expect(g.move(at(51, 0))).toEqual({ kind: "none" });
    const grown = g.move(at(50, 50));
    expect(grown.kind).toBe("lasso");
    const end = g.up(at(0, 50));
    expect(end).toEqual({
      kind: "lasso",
      points: [
        { x: 0, y: 0 },
        { x: 50, y: 0 },
        { x: 50, y: 50 },
        { x: 0, y: 50 },
      ],
      crossing: false,
    });
  });

  it("drops a lasso that is no polygon and forgets on cancel", () => {
    const g = new SelectionGesture();
    g.down(at(0, 0));
    g.hold();
    g.move(at(40, 0));
    expect(g.up(at(40, 0))).toEqual({ kind: "none" });
    g.down(at(0, 0));
    g.hold();
    g.move(at(40, 0));
    g.cancel();
    expect(g.move(at(80, 80))).toEqual({ kind: "none" });
    expect(g.up(at(80, 80))).toEqual({ kind: "none" });
    // A hold with no press does nothing.
    g.hold();
    g.down(at(0, 0));
    expect(g.move(at(40, 40))).toEqual({ kind: "none" });
    expect(g.kind).toBe("window");
  });

  it("caps the number of lasso points", () => {
    const g = new SelectionGesture();
    g.down(at(0, 0));
    g.hold();
    g.move(at(10, 0));
    for (let i = 0; i < LASSO_MAX_POINTS + 50; i++) g.move(at(10 + i * 5, (i % 2) * 5));
    const end = g.up(at(0, 100));
    expect(end.kind).toBe("lasso");
    if (end.kind === "lasso") expect(end.points.length).toBeLessThanOrEqual(LASSO_MAX_POINTS + 1);
  });
});
