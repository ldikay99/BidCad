import { describe, expect, it } from "vitest";
import { isWorkbenchPath } from "./shellPath.ts";

describe("isWorkbenchPath", () => {
  it("is true for the root of the app only", () => {
    expect(isWorkbenchPath("/")).toBe(true);
    expect(isWorkbenchPath("")).toBe(true);
  });

  it("is false for every other address, which the router decides", () => {
    for (const path of ["/does/not/exist", "/index.html", "//", "/projects", "/ "]) {
      expect(isWorkbenchPath(path)).toBe(false);
    }
  });
});
