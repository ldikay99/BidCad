import { describe, expect, it } from "vitest";
import { canvasOptionsFrom } from "./canvasOptions.ts";

describe("renderer options from the address", () => {
  it("reads ?gpu and ?msaa", () => {
    expect(canvasOptionsFrom("")).toEqual({});
    expect(canvasOptionsFrom("?gpu=webgl")).toEqual({ gpu: "webgl" });
    expect(canvasOptionsFrom("?gpu=WebGL2&msaa=1")).toEqual({ gpu: "webgl", msaa: 1 });
    expect(canvasOptionsFrom("?gpu=webgpu&msaa=4")).toEqual({ gpu: "webgpu", msaa: 4 });
    expect(canvasOptionsFrom("?gpu=auto")).toEqual({ gpu: "auto" });
  });

  it("ignores values it does not know", () => {
    expect(canvasOptionsFrom("?gpu=cpu&msaa=8")).toEqual({});
  });
});
