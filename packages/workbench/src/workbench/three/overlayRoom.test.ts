import { describe, expect, it } from "vitest";
import { cornerOf, toolRows } from "./overlayRoom.ts";

const mouse = { finger: false, cubeOpen: true };

it("gives the tools a second row only where the ways to move keep their place", () => {
  expect([537, 260, 240].map((h) => toolRows(h, 56, false))).toEqual([2, 2, 1]);
  expect([537, 300].map((h) => toolRows(h, 56, true))).toEqual([2, 1]);
});

describe("the corner with the cube and the ways to move", () => {
  it("gets smaller with the height, and the ways to move are the last to go", () => {
    const at = [500, 380, 300, 180, 105, 85, 40].map((room) => cornerOf(room, mouse));
    expect(at.map((x) => x.moves)).toEqual(["large", "small", "small", "flat", "flat", null, null]);
    expect(at.map((x) => x.cube)).toEqual(["usual", "usual", "usual", "usual", "small", "small", null]);
    expect(at.map((x) => x.beside)).toEqual([false, false, true, true, true, true, true]);
  });

  it("gives the room of a closed cube to the ways to move, and fingers larger buttons", () => {
    expect(cornerOf(370, { finger: false, cubeOpen: false })).toMatchObject({
      moves: "large",
      beside: false,
    });
    expect(cornerOf(250, mouse).moves).toBe("small");
    expect(cornerOf(250, { finger: true, cubeOpen: true }).moves).toBe("flat");
  });
});
