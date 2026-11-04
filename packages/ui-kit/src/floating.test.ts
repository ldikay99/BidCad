import { describe, expect, it } from "vitest";
import { computePlacement, type PlacementInput, type Rect } from "./floating.ts";

const PHONE: Rect = { left: 0, top: 0, width: 360, height: 740 };
const DESKTOP: Rect = { left: 0, top: 0, width: 1440, height: 900 };

function base(overrides: Partial<PlacementInput>): PlacementInput {
  return {
    anchor: { left: 600, top: 400, width: 40, height: 24 },
    size: { width: 120, height: 40 },
    viewport: DESKTOP,
    side: "bottom",
    align: "center",
    offset: 6,
    padding: 8,
    ...overrides,
  };
}

function inside(viewport: Rect, size: { width: number; height: number }, x: number, y: number, pad = 8) {
  expect(x).toBeGreaterThanOrEqual(viewport.left + pad);
  expect(y).toBeGreaterThanOrEqual(viewport.top + pad);
  expect(x + size.width).toBeLessThanOrEqual(viewport.left + viewport.width - pad);
  expect(y + size.height).toBeLessThanOrEqual(viewport.top + viewport.height - pad);
}

describe("computePlacement", () => {
  it("puts the box on the preferred side, centred on the anchor", () => {
    const p = computePlacement(base({}));
    expect(p.side).toBe("bottom");
    expect(p.y).toBe(400 + 24 + 6);
    expect(p.x).toBe(620 - 60);
  });

  it("flips to the top when there is no room below", () => {
    const p = computePlacement(base({ anchor: { left: 600, top: 880, width: 40, height: 20 } }));
    expect(p.side).toBe("top");
    expect(p.y).toBe(880 - 6 - 40);
  });

  it("flips to the right of an anchor at the left edge when left is preferred", () => {
    const p = computePlacement(base({ side: "left", anchor: { left: 2, top: 300, width: 30, height: 30 } }));
    expect(p.side).toBe("right");
    expect(p.x).toBe(2 + 30 + 6);
  });

  it("shifts along the edge so a tooltip at a corner stays inside", () => {
    const size = { width: 200, height: 40 };
    const p = computePlacement(base({ size, anchor: { left: 0, top: 0, width: 24, height: 24 } }));
    inside(DESKTOP, size, p.x, p.y);
    const q = computePlacement(base({ size, anchor: { left: 1416, top: 876, width: 24, height: 24 } }));
    inside(DESKTOP, size, q.x, q.y);
  });

  it("keeps a wide box inside a 360 px phone from every anchor position", () => {
    const size = { width: 288, height: 60 };
    for (const left of [0, 100, 180, 336]) {
      for (const top of [0, 300, 716]) {
        for (const side of ["top", "bottom", "left", "right"] as const) {
          const p = computePlacement({
            anchor: { left, top, width: 24, height: 24 },
            size,
            viewport: PHONE,
            side,
            align: "center",
            offset: 6,
            padding: 8,
          });
          inside(PHONE, size, p.x, p.y);
        }
      }
    }
  });

  it("clamps a box taller than the viewport to the top padding and reports the room to scroll in", () => {
    const p = computePlacement(
      base({
        viewport: PHONE,
        size: { width: 200, height: 2000 },
        anchor: { left: 100, top: 300, width: 40, height: 24 },
      }),
    );
    expect(p.y).toBe(8);
    expect(p.maxHeight).toBeLessThanOrEqual(740 - 16);
    expect(p.maxHeight).toBeGreaterThan(0);
  });

  it("reports the room on the chosen side as the maximum height", () => {
    const p = computePlacement(
      base({ size: { width: 100, height: 100 }, anchor: { left: 10, top: 100, width: 40, height: 20 } }),
    );
    expect(p.side).toBe("bottom");
    expect(p.maxHeight).toBe(900 - 120 - 6 - 8);
  });

  it("aligns start and end to the anchor edges", () => {
    const anchor = { left: 500, top: 100, width: 200, height: 24 };
    const size = { width: 80, height: 30 };
    expect(computePlacement(base({ anchor, size, align: "start" })).x).toBe(500);
    expect(computePlacement(base({ anchor, size, align: "end" })).x).toBe(700 - 80);
  });

  it("respects a visual viewport that is offset (pinch zoom, keyboard)", () => {
    const viewport = { left: 100, top: 200, width: 360, height: 300 };
    const size = { width: 100, height: 50 };
    const p = computePlacement(
      base({ viewport, size, anchor: { left: 110, top: 205, width: 20, height: 20 }, side: "top" }),
    );
    inside(viewport, size, p.x, p.y);
  });

  it("never returns NaN for hostile numbers", () => {
    const p = computePlacement(
      base({
        size: { width: Number.NaN, height: Number.POSITIVE_INFINITY },
        offset: Number.NaN,
        padding: -4,
      }),
    );
    expect(Number.isFinite(p.x)).toBe(true);
    expect(Number.isFinite(p.y)).toBe(true);
  });
});
