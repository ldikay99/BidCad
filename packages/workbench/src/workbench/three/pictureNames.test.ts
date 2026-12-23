import { describe, expect, it } from "vitest";
import { DEFAULT_PATTERN, fileName, pictureNames } from "./pictureNames.ts";

const one = (camera: string, look = "") => ({ camera, width: 1920, height: 1080, look });

describe("names of picture files", () => {
  it("fills the pattern in", () => {
    const now = new Date(2026, 0, 5);
    expect(pictureNames(DEFAULT_PATTERN, "House.dwg", [one("Living room")], now)).toEqual(["Living room"]);
    expect(pictureNames("{drawing} - {camera}", "House.dwg", [one("Bath")], now)).toEqual(["House - Bath"]);
    expect(
      pictureNames("{number} {camera} {size} {date} {look}", "a", [one("A"), one("B", "winter")], now),
    ).toEqual(["1 A 1920x1080 2026-01-05", "2 B 1920x1080 2026-01-05 winter"]);
  });

  it("never gives the same name twice", () => {
    expect(pictureNames("{camera}", "a", [one("A"), one("a"), one("A")])).toEqual(["A", "a (2)", "A (3)"]);
    expect(pictureNames("same", "a", [one("A"), one("B")])).toEqual(["same", "same (2)"]);
  });

  it("leaves out what a file name cannot hold", () => {
    expect(fileName("../../etc/passwd")).toBe("etc passwd");
    expect(fileName('a<b>:"c"|?*\u0000\n.')).toBe("a b c");
    expect(fileName("Baño, 2º piso")).toBe("Baño, 2º piso");
    expect(fileName("nul")).toBe("nul_");
    expect(fileName("x".repeat(5000))).toHaveLength(120);
    expect(pictureNames("///", "a", [one("Sala"), one("???")])).toEqual(["Sala", "picture"]);
    expect(pictureNames("{nothing} {constructor}", "a", [one("A")])).toEqual(["nothing constructor"]);
  });
});
