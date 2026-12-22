import { describe, expect, it } from "vitest";
import { WheelKind, type WheelLike } from "./wheel.ts";

let clock = 0;
function wheel(event: Partial<WheelLike>, after = 1000): WheelLike {
  clock += after;
  return { deltaMode: 0, deltaX: 0, deltaY: 0, ctrlKey: false, shiftKey: false, timeStamp: clock, ...event };
}

describe("WheelKind", () => {
  it.each<[string, Partial<WheelLike>]>([
    ["Chrome on Windows and Linux", { deltaY: 100, wheelDeltaY: -120 }],
    ["Chrome with a scaled screen", { deltaY: 66.66, wheelDeltaY: -120 }],
    ["Chrome on Linux, 3 lines", { deltaY: 53, wheelDeltaY: -120 }],
    ["two notches at once", { deltaY: 200, wheelDeltaY: -240 }],
    ["Firefox, in lines", { deltaMode: 1, deltaY: 3 }],
    ["Firefox, in pixels", { deltaY: 57 }],
    ["with Shift, turned sideways", { deltaX: 100, wheelDeltaX: -120, shiftKey: true }],
  ])("a mouse wheel: %s", (_name, event) => {
    expect(new WheelKind().trackpad(wheel(event))).toBe(false);
  });

  it.each<[string, Partial<WheelLike>]>([
    ["a slow start", { deltaY: 1, wheelDeltaY: -3 }],
    ["on a Mac, forty pixels", { deltaY: 40, wheelDeltaY: -120 }],
    ["on Windows, fractions", { deltaY: 3.75, wheelDeltaY: -4 }],
    ["sideways", { deltaX: 12, wheelDeltaX: -36 }],
    ["slanting", { deltaX: 4, deltaY: 90, wheelDeltaX: -12, wheelDeltaY: -270 }],
    ["Firefox", { deltaY: 2.4 }],
    ["a pinch", { deltaY: -1.3, ctrlKey: true, wheelDeltaY: 120.5 }],
  ])("fingers: %s", (_name, event) => {
    expect(new WheelKind().trackpad(wheel(event))).toBe(true);
  });

  it("decides once per gesture: a fast swipe stays a swipe", () => {
    const kind = new WheelKind();
    expect(kind.trackpad(wheel({ deltaY: 4, wheelDeltaY: -12 }))).toBe(true);
    expect(kind.trackpad(wheel({ deltaY: 120, wheelDeltaY: -360 }, 16))).toBe(true);
    expect(kind.trackpad(wheel({ deltaY: 100, wheelDeltaY: -120 }))).toBe(false);
  });
});
