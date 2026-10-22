import type { ColorInfo } from "@bidcad/engine-client";
import { useI18n } from "../../i18n/index.ts";
import { colorLabel, formatMm, lineweightLabel } from "./format.ts";

/** Words for the engine's colour and lineweight values, in the language in force. */
export function useValueText() {
  const { t, locale } = useI18n();
  return {
    byLayer: t("ByLayer"),
    byBlock: t("ByBlock"),
    color(color: ColorInfo): string {
      const label = colorLabel(color);
      switch (label.kind) {
        case "byLayer":
          return t("ByLayer");
        case "byBlock":
          return t("ByBlock");
        case "rgb":
          return label.hex;
        case "index":
          return String(label.index);
        case "named":
          return {
            Red: t("Red"),
            Yellow: t("Yellow"),
            Green: t("Green"),
            Cyan: t("Cyan"),
            Blue: t("Blue"),
            Magenta: t("Magenta"),
            White: t("White"),
          }[label.name];
      }
    },
    lineweight(value: number): string {
      const label = lineweightLabel(value);
      switch (label.kind) {
        case "byLayer":
          return t("ByLayer");
        case "byBlock":
          return t("ByBlock");
        case "default":
          return t("Default");
        case "mm":
          return t("{mm} mm", { mm: formatMm(label.mm, locale) });
      }
    },
    /** A name the engine gives a property (`ByLayer`, `Red`, `Default`); anything else is shown as it is. */
    engineName(name: string): string {
      switch (name) {
        case "ByLayer":
          return t("ByLayer");
        case "ByBlock":
          return t("ByBlock");
        case "Default":
          return t("Default");
        case "Red":
          return t("Red");
        case "Yellow":
          return t("Yellow");
        case "Green":
          return t("Green");
        case "Cyan":
          return t("Cyan");
        case "Blue":
          return t("Blue");
        case "Magenta":
          return t("Magenta");
        case "White":
          return t("White");
        default:
          return name;
      }
    },
    /** A linetype name: ByLayer and ByBlock are words of the interface, the others are the drawing's own. */
    linetype(name: string): string {
      if (name === "ByLayer") return t("ByLayer");
      if (name === "ByBlock") return t("ByBlock");
      return name;
    },
  };
}
