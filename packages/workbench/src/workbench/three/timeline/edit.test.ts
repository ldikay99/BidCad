import { describe, expect, it } from "vitest";
import { animationOf, easeOf } from "./animation.ts";
import {
  copy,
  duplicate,
  move,
  paste,
  placeOfShot,
  remove,
  reorder,
  spanOf,
  stretch,
  timeOfMark,
} from "./edit.ts";
import { easeId } from "./names.ts";

const key = (n: number, time: number, shot = 1) => ({ key: n, time, shot, lens: 24, position: [n, 0, 0] });
const A = animationOf({
  handle: "A1",
  seconds: 10,
  keys: [key(1, 0), key(2, 4), key(3, 4, 2), key(4, 10, 2)],
  shots: [
    { shot: 1, name: "", first: 1, last: 2, from: 0, to: 4 },
    { shot: 2, name: "Garden", first: 3, last: 4, from: 4, to: 10 },
  ],
  tracks: [
    {
      channel: "exposure",
      keys: [
        { time: 1, value: 0 },
        { time: 5, value: 1, ease: "hold" },
      ],
    },
  ],
});
const marks = (...m: string[]) => new Set(m);

describe("what a gesture asks of the engine", () => {
  it("moves the chosen keys, and the later ones too with ripple", () => {
    const alone = move(A, marks("c2"), 1, false);
    expect(alone.changes).toEqual([{ do: "move", keys: [2], by: 1 }]);
    expect(alone.place("c4", 10)).toBe(10);
    const all = move(A, marks("c2", "exposure:0"), 1, true);
    expect(all.changes[0]).toEqual({ do: "move", keys: [2], by: 1, ripple: true });
    expect(all.place("c4", 10)).toBe(11);
    expect(all.place("c1", 0)).toBe(0);
    expect(all.changes[1]).toEqual({
      do: "track",
      channel: "exposure",
      keys: [
        { time: 2, value: 0 },
        { time: 6, value: 1, ease: "hold" },
      ],
    });
  });

  it("stretches about one end", () => {
    const d = stretch(A, marks("c1", "c2"), 0, 2, true);
    expect(d.changes).toEqual([
      { do: "move", keys: [3, 4], by: 4 },
      { do: "stretch", keys: [1, 2], from: 0, factor: 2 },
    ]);
    expect(d.place("c2", 4)).toBe(8);
    expect(d.place("c4", 10)).toBe(14);
  });

  it("duplicates, takes away, and puts copies somewhere else with their cuts", () => {
    expect(duplicate(A, marks("c1", "c2"), 6)).toEqual([{ do: "copy", keys: [1, 2], to: 6 }]);
    expect(remove(A, marks("exposure:0", "exposure:1"), false)).toEqual([
      { do: "track", channel: "exposure", keys: null },
    ]);
    const copied = copy(A, marks("c2", "c3", "exposure:1"));
    expect(copied && paste(A, copied, 20)).toEqual([
      { do: "add", time: 20, position: [2, 0, 0], lens: 24 },
      { do: "add", time: 20.05, position: [3, 0, 0], lens: 24, cut: true },
      {
        do: "track",
        channel: "exposure",
        keys: [
          { time: 1, value: 0 },
          { time: 5, value: 1, ease: "hold" },
          { time: 21, value: 1, ease: "hold" },
        ],
      },
    ]);
    expect(copy(A, marks())).toBeNull();
  });

  it("puts a shot before another", () => {
    expect(placeOfShot(A.shots, 2, 1)).toBe(0);
    expect(placeOfShot(A.shots, 2, 7)).toBe(1);
    expect(reorder(A, 2, 1)).toEqual([]);
    expect(reorder(A, 2, 0)).toEqual([
      { do: "move", keys: [1, 2], by: 17 },
      { do: "move", keys: [3, 4], by: 7 },
      { do: "move", keys: [1, 2, 3, 4], by: -11 },
    ]);
  });

  it("knows the moments of marks", () => {
    expect(timeOfMark(A, "exposure:1")).toBe(5);
    expect(timeOfMark(A, "c9")).toBeNull();
    expect(spanOf(A, marks("c2", "exposure:0"))).toEqual({ from: 1, to: 4 });
    expect(spanOf(A, marks())).toBeNull();
  });

  it("reads curves of time by name and by number", () => {
    expect(easeId(easeOf("inOut"))).toBe("inOut");
    expect(easeId(easeOf([0, 0, 1, 1]))).toBe("linear");
    expect(easeId(easeOf(null))).toBe("auto");
    expect(easeId(easeOf([0.1, 0.9, 0.2, 1]))).toBeNull();
    expect(easeOf([1, "x"])).toBeNull();
  });
});
