import type { I18n } from "@bidcad/i18n";

/** The categories of 3D objects, as the engine names them. */
export const CATEGORIES = [
  "wall",
  "floor",
  "ceiling",
  "roof",
  "door",
  "window",
  "stair",
  "railing",
  "structure",
  "foundation",
  "furniture",
  "fixture",
  "appliance",
  "lighting",
  "decoration",
  "vegetation",
  "vehicle",
  "site",
  "coldWater",
  "hotWater",
  "drainage",
  "vent",
  "gas",
  "supplyAir",
  "returnAir",
  "exhaustAir",
  "electrical",
  "data",
  "generic",
] as const;

export type Category = (typeof CATEGORIES)[number];

export function categoryNames(t: I18n["t"]): Readonly<Record<Category, string>> {
  return {
    wall: t("Walls"),
    floor: t("Floors"),
    ceiling: t("Ceilings"),
    roof: t("Roofs"),
    door: t("Doors"),
    window: t("Windows"),
    stair: t("Stairs"),
    railing: t("Railings"),
    structure: t("Structure"),
    foundation: t("Foundations"),
    furniture: t("Furniture"),
    fixture: t("Fixtures"),
    appliance: t("Appliances"),
    lighting: t("Lighting"),
    decoration: t("Decoration"),
    vegetation: t("Plants"),
    vehicle: t("Vehicles"),
    site: t("Site"),
    coldWater: t("Cold water"),
    hotWater: t("Hot water"),
    drainage: t("Drainage"),
    vent: t("Venting"),
    gas: t("Gas"),
    supplyAir: t("Supply air"),
    returnAir: t("Return air"),
    exhaustAir: t("Exhaust air"),
    electrical: t("Electrical"),
    data: t("Data and phone"),
    generic: t("Other solids"),
  };
}

/** The name of a category the engine answered; an unknown one is shown as it is. */
export function categoryName(names: Readonly<Record<Category, string>>, category: string): string {
  return Object.hasOwn(names, category) ? names[category as Category] : category;
}
