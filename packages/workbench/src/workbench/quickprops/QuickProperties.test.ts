import type { View } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { boundsOf, panelPosition } from "./QuickProperties.tsx";

const VIEW: View = {
  center: { x: 0, y: 0 },
  height: 100,
  viewportWidth: 800,
  viewportHeight: 600,
  dpr: 1,
  pixelSize: 1,
};

describe("panelPosition", () => {
  it("puts the panel right of the selection, level with its top", () => {
    // World (10, 20)–(50, 60): the top right corner is at pixel (450, 240).
    expect(
      panelPosition(VIEW, [
        [10, 20],
        [50, 60],
      ]),
    ).toEqual({ left: 464, top: 240 });
  });

  it("goes to the left of the selection when the right has no room", () => {
    const place = panelPosition(VIEW, [
      [200, -100],
      [330, -50],
    ]);
    expect(place.left).toBeLessThan(400 + 200 - 248);
    expect(place.left).toBeGreaterThanOrEqual(14);
  });

  it("stays inside the canvas", () => {
    const place = panelPosition(VIEW, [
      [-2000, -2000],
      [-1900, 5000],
    ]);
    expect(place.left).toBeGreaterThanOrEqual(14);
    expect(place.top).toBeGreaterThanOrEqual(14);
    expect(place.left + 248).toBeLessThanOrEqual(800);
    expect(place.top + 300).toBeLessThanOrEqual(600);
  });
});

describe("boundsOf", () => {
  it("joins the bounds of the described objects", () => {
    const object = (b: [[number, number], [number, number]] | undefined) => ({
      handle: "1",
      type: "Line",
      layer: "0",
      color: "",
      linetype: "",
      lineweight: "",
      ltscale: undefined,
      transparency: "",
      geometry: {},
      derived: {},
      bounds: b,
    });
    const summary = { count: 2, kinds: [], common: {}, entities: [] } as never;
    expect(
      boundsOf({
        summary,
        objects: [
          object([
            [0, 5],
            [10, 6],
          ]),
          object(undefined),
          object([
            [-3, 0],
            [4, 20],
          ]),
        ],
      }),
    ).toEqual([
      [-3, 0],
      [10, 20],
    ]);
    expect(boundsOf({ summary, objects: [] })).toBeNull();
  });
});
