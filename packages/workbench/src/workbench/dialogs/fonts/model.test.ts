import { describe, expect, it } from "vitest";
import {
  bundledFor,
  fontState,
  fontsFromEngine,
  missingForNotice,
  otherRegistered,
  sizeText,
} from "./model.ts";

const status = fontsFromEngine({
  stroke: "BidCad Stroke",
  fontAlt: "",
  registered: [
    { name: "arial", kind: "truetype" },
    { name: "liberationsans-regular", kind: "truetype" },
    { name: "gill sans", kind: "truetype" },
    { name: "mine.ttf", kind: "truetype" },
    { name: "romans.shx", kind: "shape" },
    { kind: "shape" },
  ],
  drawing: [
    {
      name: "romans.shx",
      use: "font",
      styles: ["Standard", "Notes"],
      found: false,
      kind: "builtin",
      drawnWith: "BidCad Stroke",
    },
    { name: "Arial", use: "font", styles: ["Titles"], found: true, kind: "truetype", drawnWith: "Arial" },
    {
      name: "bigfont.shx",
      use: "bigFont",
      styles: ["Standard"],
      found: false,
      kind: "builtin",
      drawnWith: "BidCad Stroke",
    },
    { name: "Futura", use: "mtext", styles: [], found: false, kind: "builtin", drawnWith: "BidCad Stroke" },
    { name: "txt", use: "font", styles: ["Old"], found: false, kind: "builtin", drawnWith: "BidCad Stroke" },
    {
      name: "ROMANS.SHX",
      use: "mtext",
      styles: [],
      found: false,
      kind: "builtin",
      drawnWith: "BidCad Stroke",
    },
    { name: "", use: "font" },
    "junk",
  ],
  missing: ["romans.shx", "bigfont.shx", 3],
});

describe("the fonts command's answer", () => {
  it("is read defensively", () => {
    expect(status.drawing).toHaveLength(6);
    expect(status.registered).toHaveLength(5);
    expect(status.missing).toEqual(["romans.shx", "bigfont.shx"]);
    expect(fontsFromEngine(null)).toEqual({
      stroke: "BidCad Stroke",
      fontAlt: "",
      registered: [],
      drawing: [],
      missing: [],
    });
  });

  it("shows bundled stand-ins, available fonts and missing ones", () => {
    const [romans, arial, big, futura] = status.drawing;
    expect(romans && fontState(romans)).toEqual({ state: "missing", substitute: "BidCad Stroke" });
    expect(arial && fontState(arial)).toEqual({ state: "bundled", family: "Liberation Sans" });
    expect(big && fontState(big)).toEqual({ state: "missing", substitute: "BidCad Stroke" });
    expect(futura && fontState(futura)).toEqual({ state: "missing", substitute: "BidCad Stroke" });
    expect(bundledFor("times new roman")).toBe("Liberation Serif");
    expect(bundledFor("romans.shx")).toBeNull();
  });

  it("tells about each font nothing can draw once, but not stroke font names without an extension", () => {
    expect(missingForNotice(status)).toEqual(["bigfont.shx", "Futura", "romans.shx"]);
  });

  it("lists installed fonts apart from bundled and library fonts", () => {
    expect(otherRegistered(status.registered, [{ name: "mine.ttf" }]).map((f) => f.name)).toEqual([
      "gill sans",
    ]);
  });

  it("writes sizes for people", () => {
    expect(sizeText(900)).toBe("900 B");
    expect(sizeText(4096)).toBe("4 KB");
    expect(sizeText(3 * 1024 * 1024)).toBe("3.0 MB");
  });
});
