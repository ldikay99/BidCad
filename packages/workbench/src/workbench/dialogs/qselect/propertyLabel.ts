import type { I18n } from "@bidcad/i18n";

type Translate = I18n["t"];

/**
 * The label of a property the engine lists for Quick Select. The engine names the coordinates of a point by
 * joining the point's name and its axis (`centerX` is the X of the centre, `aZ` the Z of point a); those are
 * translated as "<point name> <axis>". Names the table does not know are shown as the engine names them.
 */
export function propertyLabel(name: string, t: Translate): string {
  const coordinate = /^([a-z]+)([XYZ])$/.exec(name);
  if (coordinate !== null) {
    const base = coordinate[1] ?? "";
    const axis = coordinate[2] ?? "";
    return pointLabel(base, axis, t) ?? name;
  }
  return namedLabel(name, t) ?? name;
}

function pointLabel(base: string, axis: string, t: Translate): string | undefined {
  switch (base) {
    case "center":
      return t("Center {axis}", { axis });
    case "start":
      return t("Start {axis}", { axis });
    case "end":
      return t("End {axis}", { axis });
    case "insert":
      return t("Insertion {axis}", { axis });
    case "a":
      return t("Point A {axis}", { axis });
    case "b":
      return t("Point B {axis}", { axis });
    case "p":
      return t("Point {axis}", { axis });
    case "major":
      return t("Major axis {axis}", { axis });
    default:
      return undefined;
  }
}

function namedLabel(name: string, t: Translate): string | undefined {
  switch (name) {
    case "type":
      return t("Type");
    case "layer":
      return t("Layer");
    case "color":
      return t("Color");
    case "linetype":
      return t("Linetype");
    case "lineweight":
      return t("Lineweight");
    case "ltscale":
      return t("Linetype scale");
    case "transparency":
      return t("Transparency");
    case "visible":
      return t("Visible");
    case "handle":
      return t("Handle");
    case "annotative":
      return t("Annotative");
    case "radius":
      return t("Radius");
    case "diameter":
      return t("Diameter");
    case "length":
      return t("Length");
    case "angle":
      return t("Angle");
    case "area":
      return t("Area");
    case "height":
      return t("Height");
    case "rotation":
      return t("Rotation");
    case "circumference":
      return t("Circumference");
    case "arcLength":
      return t("Arc length");
    case "totalAngle":
      return t("Total angle");
    case "start":
      return t("Start angle");
    case "end":
      return t("End angle");
    default:
      return undefined;
  }
}
