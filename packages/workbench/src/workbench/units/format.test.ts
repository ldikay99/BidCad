import { describe, expect, it } from "vitest";
import {
  anglePrecisionSamples,
  formatAngle,
  formatLength,
  formatPoint,
  isAngleType,
  isLengthType,
  lengthPrecisionSamples,
} from "./format.ts";

describe("formatLength", () => {
  it("shows decimal units with the precision", () => {
    expect(formatLength(1.5, 2, 4)).toBe("1.5000");
    expect(formatLength(1.5, 2, 0)).toBe("2");
    expect(formatLength(-0.25, 2, 2)).toBe("-0.25");
  });

  it("shows scientific units with a two digit exponent", () => {
    expect(formatLength(1234.5, 1, 2)).toBe("1.23E+03");
    expect(formatLength(0.00123, 1, 1)).toBe("1.2E-03");
  });

  it("shows engineering units as feet and decimal inches", () => {
    expect(formatLength(27.5, 3, 2)).toBe(`2'-3.50"`);
    expect(formatLength(11.999, 3, 1)).toBe(`1'-0.0"`);
    expect(formatLength(-13, 3, 0)).toBe(`-1'-1"`);
  });

  it("shows architectural units as feet and fractional inches", () => {
    expect(formatLength(63.5, 4, 3)).toBe(`5'-3 1/2"`);
    expect(formatLength(36, 4, 3)).toBe(`3'-0"`);
    expect(formatLength(0.25, 4, 3)).toBe(`0'-1/4"`);
    expect(formatLength(11.99, 4, 2)).toBe(`1'-0"`);
  });

  it("shows fractional units without feet", () => {
    expect(formatLength(3.5, 5, 3)).toBe("3 1/2");
    expect(formatLength(0.75, 5, 4)).toBe("3/4");
    expect(formatLength(2, 5, 4)).toBe("2");
  });

  it("clamps the precision and survives non-numbers", () => {
    expect(formatLength(1, 2, 99)).toBe("1.00000000");
    expect(formatLength(1, 2, -3)).toBe("1");
    expect(formatLength(Number.NaN, 2, 4)).toBe("—");
  });

  it("formats a point in all three coordinates", () => {
    expect(formatPoint(1, 2, 2, 1)).toBe("1.0, 2.0, 0.0");
  });
});

describe("formatAngle", () => {
  it("shows decimal degrees, gradians and radians", () => {
    expect(formatAngle(45, 0, 2)).toBe("45.00");
    expect(formatAngle(90, 2, 1)).toBe("100.0g");
    expect(formatAngle(180, 3, 4)).toBe("3.1416r");
  });

  it("shows degrees, minutes and seconds", () => {
    expect(formatAngle(45.5, 1, 1)).toBe("45d30'");
    expect(formatAngle(45.5125, 1, 2)).toBe(`45d30'45"`);
    expect(formatAngle(10.000278, 1, 3)).toBe(`10d00'01.0"`);
    expect(formatAngle(30, 1, 0)).toBe("30d");
  });

  it("shows surveyor's bearings", () => {
    expect(formatAngle(45, 4, 0)).toBe("N 45d E");
    expect(formatAngle(135, 4, 0)).toBe("N 45d W");
    expect(formatAngle(225, 4, 0)).toBe("S 45d W");
    expect(formatAngle(315, 4, 0)).toBe("S 45d E");
    expect(formatAngle(0, 4, 0)).toBe("E");
    expect(formatAngle(90, 4, 0)).toBe("N");
  });
});

describe("precision samples", () => {
  it("lists nine choices for every type", () => {
    for (const type of [1, 2, 3, 4, 5]) expect(lengthPrecisionSamples(type)).toHaveLength(9);
    for (const type of [0, 1, 2, 3, 4]) expect(anglePrecisionSamples(type)).toHaveLength(9);
  });

  it("shows what each precision looks like", () => {
    expect(lengthPrecisionSamples(2)[3]).toBe("0.000");
    expect(lengthPrecisionSamples(4)[2]).toBe(`0'-0/4"`);
    expect(anglePrecisionSamples(1)[3]).toBe(`0d00'00.0"`);
  });
});

describe("type guards", () => {
  it("accept only the engine's codes", () => {
    expect([0, 1, 2, 3, 4, 5, 6].filter(isLengthType)).toEqual([1, 2, 3, 4, 5]);
    expect([-1, 0, 4, 5].filter(isAngleType)).toEqual([0, 4]);
  });
});
