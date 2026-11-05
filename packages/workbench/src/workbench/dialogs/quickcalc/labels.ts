import { useI18n } from "../../../i18n/index.ts";
import type { PickKind, UnitKind } from "./model.ts";

/** The words of QuickCalc (every one a literal `t()` call, so the catalogs can find it). */
export function useQuickCalcLabels(): {
  pickMessage: (kind: PickKind, index: number) => string;
  pickName: (kind: PickKind) => string;
  group: (group: "math" | "geometry") => string;
  unitKind: (kind: UnitKind) => string;
  keyName: (label: string) => string | undefined;
} {
  const { t } = useI18n();
  return {
    pickMessage: (kind, index) => {
      switch (kind) {
        case "point":
          return t("Pick a point.");
        case "distance":
          return index === 0 ? t("Pick the first point.") : t("Pick the second point.");
        case "angle":
          return index === 0 ? t("Pick the start of the line.") : t("Pick the end of the line.");
        case "intersection":
          return [
            t("Pick the first point of the first line."),
            t("Pick the second point of the first line."),
            t("Pick the first point of the second line."),
            t("Pick the second point of the second line."),
          ][index] as string;
      }
    },
    pickName: (kind) => {
      switch (kind) {
        case "point":
          return t("Coordinates of a point");
        case "distance":
          return t("Distance between two points");
        case "angle":
          return t("Angle of a line");
        case "intersection":
          return t("Intersection of two lines");
      }
    },
    group: (group) => (group === "math" ? t("Math functions") : t("Geometry functions")),
    unitKind: (kind) => {
      switch (kind) {
        case "length":
          return t("Length");
        case "area":
          return t("Area");
        case "volume":
          return t("Volume");
        case "angle":
          return t("Angle");
      }
    },
    keyName: (label) => {
      switch (label) {
        case "(":
          return t("Open parenthesis");
        case ")":
          return t("Close parenthesis");
        case "^":
          return t("Power");
        case "/":
          return t("Divide");
        case "*":
          return t("Multiply");
        case "-":
          return t("Subtract");
        case "+":
          return t("Add");
        case ",":
          return t("Comma");
        case ".":
          return t("Decimal point");
        case "[":
          return t("Open point bracket");
        case "pi":
          return t("Pi");
        case "ans":
          return t("Last result");
        default:
          return undefined;
      }
    },
  };
}
