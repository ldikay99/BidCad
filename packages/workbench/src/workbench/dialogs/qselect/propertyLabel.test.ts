import { createI18n } from "@bidcad/i18n";
import { describe, expect, it } from "vitest";
import { propertyLabel } from "./propertyLabel.ts";

const { t } = createI18n({ locale: "en" });

describe("propertyLabel", () => {
  it("names the coordinates of a point", () => {
    expect(propertyLabel("centerX", t)).toBe("Center X");
    expect(propertyLabel("centerY", t)).toBe("Center Y");
    expect(propertyLabel("aX", t)).toBe("Point A X");
    expect(propertyLabel("bZ", t)).toBe("Point B Z");
    expect(propertyLabel("insertY", t)).toBe("Insertion Y");
  });

  it("names the named properties", () => {
    expect(propertyLabel("circumference", t)).toBe("Circumference");
    expect(propertyLabel("ltscale", t)).toBe("Linetype scale");
    expect(propertyLabel("arcLength", t)).toBe("Arc length");
  });

  it("shows a name the table does not know as the engine names it", () => {
    expect(propertyLabel("someEngineField", t)).toBe("someEngineField");
    expect(propertyLabel("qX", t)).toBe("qX");
  });
});
