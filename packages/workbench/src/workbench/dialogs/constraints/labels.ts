import { useI18n } from "../../../i18n/index.ts";
import type { AutoType } from "./model.ts";

const GEOMETRIC: Record<string, AutoType | undefined> = {
  coincident: "Coincident",
  collinear: "Collinear",
  concentric: "Concentric",
  equal: "Equal",
  fix: "Fix",
  horizontal: "Horizontal",
  parallel: "Parallel",
  perpendicular: "Perpendicular",
  smooth: "Smooth",
  symmetric: "Symmetric",
  tangent: "Tangent",
  vertical: "Vertical",
};

/** The words of the constraint lists (every one a literal `t()` call, so the catalogs can find it). */
export function useConstraintLabels(): {
  geometric: (type: AutoType) => string;
  kind: (kind: string) => string;
} {
  const { t } = useI18n();
  const geometric = (type: AutoType): string => {
    switch (type) {
      case "Coincident":
        return t("Coincident");
      case "Collinear":
        return t("Collinear");
      case "Concentric":
        return t("Concentric");
      case "Equal":
        return t("Equal");
      case "Fix":
        return t("Fix");
      case "Horizontal":
        return t("Horizontal");
      case "Parallel":
        return t("Parallel");
      case "Perpendicular":
        return t("Perpendicular");
      case "Smooth":
        return t("Smooth");
      case "Symmetric":
        return t("Symmetric");
      case "Tangent":
        return t("Tangent");
      case "Vertical":
        return t("Vertical");
    }
  };
  const kind = (value: string): string => {
    switch (value) {
      case "distance:aligned":
        return t("Aligned distance");
      case "distance:horizontal":
        return t("Horizontal distance");
      case "distance:vertical":
        return t("Vertical distance");
      case "angular":
        return t("Angle");
      case "radius":
        return t("Radius");
      case "diameter":
        return t("Diameter");
      default: {
        const known = GEOMETRIC[value.toLowerCase()];
        return known === undefined ? value : geometric(known);
      }
    }
  };
  return { geometric, kind };
}
