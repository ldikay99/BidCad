import { useI18n } from "../../i18n/index.ts";

/**
 * Translations of the English names the engine sends for snaps, tracking paths, object types and grip
 * options. A name the table does not know is shown as the engine wrote it.
 */
export function useCanvasLabels(): (name: string) => string {
  const { t } = useI18n();
  const names: Readonly<Record<string, string>> = {
    Endpoint: t("Endpoint"),
    Midpoint: t("Midpoint"),
    Center: t("Center"),
    "Geometric Center": t("Geometric Center"),
    Node: t("Node"),
    Quadrant: t("Quadrant"),
    Intersection: t("Intersection"),
    Extension: t("Extension"),
    Insertion: t("Insertion"),
    Perpendicular: t("Perpendicular"),
    Tangent: t("Tangent"),
    Nearest: t("Nearest"),
    "Apparent Intersection": t("Apparent Intersection"),
    Parallel: t("Parallel"),
    Polar: t("Polar"),
    Line: t("Line"),
    Point: t("Point"),
    Circle: t("Circle"),
    Arc: t("Arc"),
    Ellipse: t("Ellipse"),
    Polyline: t("Polyline"),
    "3D Polyline": t("3D Polyline"),
    Spline: t("Spline"),
    Ray: t("Ray"),
    Xline: t("Xline"),
    Text: t("Text"),
    MText: t("MText"),
    Dimension: t("Dimension"),
    Hatch: t("Hatch"),
    Insert: t("Insert"),
    "Add Vertex": t("Add Vertex"),
    "Remove Vertex": t("Remove Vertex"),
    "Convert to Arc": t("Convert to Arc"),
    "Convert to Line": t("Convert to Line"),
    Lengthen: t("Lengthen"),
    Radius: t("Radius"),
    Stretch: t("Stretch"),
  };
  return (name) => names[name] ?? name;
}
