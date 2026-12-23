import { describe, expect, it } from "vitest";
import { clock, fitZoom, readClock, snap, ticks, timeOf, toFrame, xOf } from "./scale.ts";

describe("time on the screen", () => {
  it("goes from moments to pixels and back", () => {
    expect(timeOf(xOf(3.5, 40), 40)).toBeCloseTo(3.5);
    expect(timeOf(-50, 40)).toBe(0);
    // All of it fits, with room to go on.
    expect(xOf(10, fitZoom(10, 600))).toBeLessThan(560);
    expect(fitZoom(0, 0)).toBeGreaterThan(0);
  });

  it("writes seconds when they are far apart and images when they are near", () => {
    const far = ticks(0, 60, 10, 30).filter((k) => k.label !== null);
    expect(far.map((k) => k.label).slice(0, 3)).toEqual(["0:00", "0:10", "0:20"]);
    const near = ticks(0, 1, 800, 24).filter((k) => k.label !== null);
    expect(near.map((k) => k.label).slice(0, 3)).toEqual(["0:00:00", "0:00:02", "0:00:04"]);
    expect(ticks(0, 1e9, 0.5, 30).length).toBeLessThan(2100);
  });

  it("writes and reads moments", () => {
    expect(clock(65.5, 30)).toBe("1:05:15");
    expect(clock(1.9999999, 24)).toBe("0:02:00");
    expect(readClock("5", 30)).toBe(5);
    expect(readClock("5,5", 30)).toBe(5.5);
    expect(readClock("1:05", 30)).toBe(65);
    expect(readClock("0:05:15", 30)).toBe(5.5);
    for (const bad of ["", "a", "1:", "-3", "1:2:3:4", "Infinity"]) expect(readClock(bad, 30)).toBeNull();
  });

  it("jumps to keys before seconds, and to images when nothing is near", () => {
    const o = { marks: [3.9], perSecond: 50, fps: 30, off: false };
    expect(snap(3.95, o)).toEqual({ time: 3.9, on: 3.9 });
    expect(snap(5.05, o)).toEqual({ time: 5, on: 5 });
    expect(snap(4.512, o)).toEqual({ time: toFrame(4.512, 30), on: null });
    expect(snap(3.95, { ...o, off: true }).on).toBeNull();
    // Seconds that are close together would catch everything.
    expect(snap(5.05, { ...o, perSecond: 5, marks: [] }).on).toBeNull();
  });
});
