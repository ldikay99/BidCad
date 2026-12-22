import { describe, expect, it } from "vitest";
import { dateText, dayName, timeText } from "./sun.ts";

describe("sun time", () => {
  it("writes the date and the time the sun command reads", () => {
    expect(dateText(1)).toBe("2026-01-01");
    expect(dateText(172)).toBe("2026-06-21");
    expect(timeText(14 * 60 + 30)).toBe("14:30");
    expect(timeText(5)).toBe("00:05");
    expect(timeText(24 * 60)).toBe("23:59");
  });

  it("names the day in the person's language", () => {
    expect(dayName(172, "en-US")).toBe("June 21");
  });
});
