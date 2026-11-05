import { describe, expect, it } from "vitest";
import {
  ARCHITECTURAL_SCALES,
  DEFAULT_PAPER,
  initialValues,
  PAPERS,
  RATIO_SCALES,
  scalesFor,
  setupFrom,
  unitsForLocale,
  validRatio,
} from "./model.ts";

describe("unitsForLocale", () => {
  it("follows the region, as the engine does", () => {
    expect(unitsForLocale("en-US")).toBe("imperial");
    expect(unitsForLocale("es_US")).toBe("imperial");
    expect(unitsForLocale("en-LR")).toBe("imperial");
    expect(unitsForLocale("en-GB")).toBe("metric");
    expect(unitsForLocale("en-ES")).toBe("metric");
    expect(unitsForLocale("es-419")).toBe("metric");
  });

  it("takes a plain `en` as inches and any other bare language as metric", () => {
    expect(unitsForLocale("en")).toBe("imperial");
    expect(unitsForLocale("de")).toBe("metric");
  });
});

describe("the choices", () => {
  it("opens on the region's units, 1:1 and the engine's own sheets", () => {
    expect(initialValues("en-GB")).toEqual({
      units: "metric",
      scale: "1:1",
      customScale: "",
      paper: DEFAULT_PAPER,
    });
    expect(initialValues("en-US").units).toBe("imperial");
  });

  it("offers the architectural scales only to inch drawings", () => {
    expect(scalesFor("metric")).toEqual(RATIO_SCALES);
    expect(scalesFor("imperial")).toEqual([...RATIO_SCALES, ...ARCHITECTURAL_SCALES]);
  });

  it("lists metric papers for metric drawings and inch papers for inch ones", () => {
    expect(PAPERS.filter((p) => p.units === "metric").map((p) => p.value)).toContain("A3");
    expect(PAPERS.filter((p) => p.units === "imperial").map((p) => p.value)).toContain("Letter");
  });
});

describe("validRatio", () => {
  it("accepts two positive numbers around a colon", () => {
    for (const ok of ["1:75", "2:1", " 1 : 12.5 ", "10:1"]) expect(validRatio(ok)).toBe(true);
  });

  it("refuses everything else", () => {
    for (const bad of ["", "75", "1:0", "0:1", "1:", ":1", "a:b", "1:2:3", "-1:2", "1,5:2"]) {
      expect(validRatio(bad)).toBe(false);
    }
  });
});

describe("setupFrom", () => {
  it("sends the units and the listed scale, and no paper when the default is kept", () => {
    expect(setupFrom({ units: "metric", scale: "1:50", customScale: "", paper: DEFAULT_PAPER })).toEqual({
      units: "metric",
      scale: "1:50",
    });
  });

  it("lets a typed scale win over the list and passes a chosen paper", () => {
    expect(setupFrom({ units: "metric", scale: "1:50", customScale: " 1 : 75 ", paper: "A3" })).toEqual({
      units: "metric",
      scale: "1:75",
      paper: "A3",
    });
  });
});
