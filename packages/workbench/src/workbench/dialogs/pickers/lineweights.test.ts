import { describe, expect, it } from "vitest";
import { lineweightCodes, lineweightParam } from "./lineweights.ts";

describe("lineweight choices", () => {
  it("offers ByLayer and ByBlock only where they are allowed, then Default and the standard weights", () => {
    const layer = lineweightCodes({ byLayer: false, byBlock: false });
    expect(layer[0]).toBe(-3);
    expect(layer).toContain(25);
    expect(layer).toContain(211);
    const all = lineweightCodes({ byLayer: true, byBlock: true });
    expect(all.slice(0, 3)).toEqual([-1, -2, -3]);
  });

  it("maps codes to the parameter the engine reads", () => {
    expect(lineweightParam(-1)).toBe("ByLayer");
    expect(lineweightParam(-2)).toBe("ByBlock");
    expect(lineweightParam(-3)).toBe("Default");
    expect(lineweightParam(25)).toBe(0.25);
    expect(lineweightParam(0)).toBe(0);
  });
});
