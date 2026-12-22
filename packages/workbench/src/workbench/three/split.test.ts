import type { Split3dInfo } from "@bidcad/protocol";
import { describe, expect, it } from "vitest";
import { screenToWorld, worldToScreen } from "../canvas/view.ts";
import { canvasCursor } from "../canvas/viewCursor.ts";
import { halfAt, in3d, shownSplit, wantsSplit } from "./split.ts";

const SPLIT: Split3dInfo = {
  shown: true,
  plan: { x: 0, y: 0, width: 397, height: 600 },
  model: { x: 403, y: 0, width: 397, height: 600 },
  stacked: false,
  ratio: 0.5,
  swap: false,
  direction: "auto",
  active: "plan",
};

// biome-ignore lint/suspicious/noExplicitAny: only the fields these functions read.
const state = (view3d: unknown, activeDoc: number | null = 0): any => ({ view3d, activeDoc, running: null });

describe("the plan and the 3D view side by side", () => {
  it("knows the view under a point", () => {
    const both = state({ on: true, split: SPLIT });
    expect([halfAt(both, 10, 10), halfAt(both, 500, 10)]).toEqual(["plan", "model"]);
    expect(halfAt(state({ on: true }), 10, 10)).toBe("model");
    expect(halfAt(state({ on: false }), 500, 10)).toBe("plan");
    expect(halfAt(state(null), 500, 10)).toBe("plan");
    // Too small for two, or a sheet in front: the one that is on has the canvas.
    const small = { ...SPLIT, shown: false };
    expect(halfAt(state({ on: false, split: small }), 500, 10)).toBe("plan");
    expect(halfAt(state({ on: true, split: small }), 10, 10)).toBe("model");
  });

  it("sends keys to the half in use", () => {
    expect(in3d(state({ on: true, split: SPLIT }))).toBe(false);
    expect(in3d(state({ on: true, split: { ...SPLIT, active: "model" } }))).toBe(true);
    expect(in3d(state({ on: true }))).toBe(true);
    expect(in3d(state({ on: true }, null))).toBe(false);
  });

  it("tells what was asked for from what shows", () => {
    const small = state({ on: false, split: { ...SPLIT, shown: false } });
    expect([wantsSplit(small), shownSplit(small)]).toEqual([true, null]);
    expect(wantsSplit(state({ on: true }))).toBe(false);
  });

  it("shows in each half what dragging does there", () => {
    const both = state({ on: true, tool: "turn", split: SPLIT });
    expect([canvasCursor(both, "plan"), canvasCursor(both, "model")]).toEqual(["none", "grab"]);
  });

  it("places what belongs to a drawing point in the plan's half", () => {
    const view = {
      center: { x: 10, y: 20 },
      height: 60,
      viewportWidth: 400,
      viewportHeight: 600,
      dpr: 1,
      pixelSize: 0.1,
      origin: { x: 403, y: 0 },
    };
    expect(worldToScreen(view, { x: 10, y: 20 })).toEqual({ x: 603, y: 300 });
    expect(screenToWorld(view, { x: 603, y: 300 })).toEqual({ x: 10, y: 20 });
  });
});
