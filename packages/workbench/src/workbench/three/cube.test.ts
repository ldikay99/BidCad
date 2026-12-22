import { describe, expect, it } from "vitest";
import { basisOf, FACES, PATCHES, turnTo, visible } from "./cube.ts";

const DEG = 180 / Math.PI;
const degrees = (t: { azimuth: number; elevation: number }) => [
  Math.round(t.azimuth * DEG) + 0,
  Math.round(t.elevation * DEG) + 0,
];

describe("view cube", () => {
  it("has 6 faces, each split in 9, covering 26 directions", () => {
    expect(FACES).toHaveLength(6);
    expect(PATCHES).toHaveLength(54);
    expect(new Set(PATCHES.map((p) => p.direction.join(","))).size).toBe(26);
  });

  it("turns to the face, edge or corner clicked (angles the engine reads)", () => {
    expect(degrees(turnTo([0, 0, 1]))).toEqual([0, 90]);
    expect(degrees(turnTo([0, 0, -1]))).toEqual([0, -90]);
    // Front looks north, left looks east.
    expect(degrees(turnTo([0, -1, 0]))).toEqual([0, 0]);
    expect(degrees(turnTo([-1, 0, 0]))).toEqual([90, 0]);
    // South-west corner looks north-east and down.
    expect(degrees(turnTo([-1, -1, 1]))).toEqual([45, 35]);
  });

  it("shows exactly the faces the camera can see", () => {
    const seen = (az: number, el: number) =>
      FACES.filter((f) => visible(f, basisOf(az, el)))
        .map((f) => f.name)
        .sort();
    expect(seen(0, 0)).toEqual(["front"]);
    expect(seen(0, Math.PI / 2)).toEqual(["top"]);
    expect(seen(Math.PI / 4, 0.6)).toEqual(["front", "left", "top"]);
  });
});
