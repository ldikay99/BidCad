import type { SelectOption } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";

/** The words of the Drawing Units lists (every one a literal `t()` call, so the catalogs can find it). */
export function useUnitLabels(): {
  lengthTypes: SelectOption[];
  angleTypes: SelectOption[];
  insertionUnits: SelectOption[];
} {
  const { t } = useI18n();
  return {
    lengthTypes: [
      { value: "1", label: t("Scientific") },
      { value: "2", label: t("Decimal") },
      { value: "3", label: t("Engineering") },
      { value: "4", label: t("Architectural") },
      { value: "5", label: t("Fractional") },
    ],
    angleTypes: [
      { value: "0", label: t("Decimal degrees") },
      { value: "1", label: t("Degrees/minutes/seconds") },
      { value: "2", label: t("Gradians") },
      { value: "3", label: t("Radians") },
      { value: "4", label: t("Surveyor's units") },
    ],
    // INSUNITS values 0 to 24, in the engine's order.
    insertionUnits: [
      { value: "0", label: t("Unitless") },
      { value: "1", label: t("Inches") },
      { value: "2", label: t("Feet") },
      { value: "3", label: t("Miles") },
      { value: "4", label: t("Millimeters") },
      { value: "5", label: t("Centimeters") },
      { value: "6", label: t("Meters") },
      { value: "7", label: t("Kilometers") },
      { value: "8", label: t("Microinches") },
      { value: "9", label: t("Mils") },
      { value: "10", label: t("Yards") },
      { value: "11", label: t("Angstroms") },
      { value: "12", label: t("Nanometers") },
      { value: "13", label: t("Microns") },
      { value: "14", label: t("Decimeters") },
      { value: "15", label: t("Decameters") },
      { value: "16", label: t("Hectometers") },
      { value: "17", label: t("Gigameters") },
      { value: "18", label: t("Astronomical units") },
      { value: "19", label: t("Light years") },
      { value: "20", label: t("Parsecs") },
      { value: "21", label: t("US survey feet") },
      { value: "22", label: t("US survey inches") },
      { value: "23", label: t("US survey yards") },
      { value: "24", label: t("US survey miles") },
    ],
  };
}
