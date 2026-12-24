import { describe, expect, it } from "vitest";
import { migrateTour, timeOf, workOf } from "./tourPrefs.ts";

describe("the choices of videos", () => {
  it("keep what an earlier version knew, but for the time of realistic images", () => {
    // It was counted for each of 16, 64 or 256 samples.
    const kept = migrateTour({
      step: "high",
      detail: "best",
      shutter: 1,
      pace: { fast: 20, realistic: 270 },
    });
    expect(kept).toMatchObject({ step: "high", shutter: 1, fps: 30, pace: { fast: 20 } });
    expect(kept.pace).not.toHaveProperty("realistic");
    expect(kept).not.toHaveProperty("detail");
    expect(migrateTour(null)).toMatchObject({ step: "fast", pace: {} });
  });

  it("tell a time by the pixels of all images", () => {
    const work = workOf({ width: 2000, height: 1000 });
    expect(timeOf({ pace: { realistic: 500 }, starts: { realistic: 4000 } }, "realistic", 300, work)).toBe(
      304_000,
    );
    expect(timeOf({ pace: {}, starts: {} }, "realistic", 300, work)).toBeNull();
  });
});
