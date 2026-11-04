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
    /** The description of a standard linetype (its pattern drawn in words); other descriptions are the drawing's own. */
    linetypeDescription(description: string): string {
      switch (description) {
        case "Solid line":
          return t("Solid line");
        case "Border __ __ . __ __ . __ __ .":
          return t("Border __ __ . __ __ . __ __ .");
        case "Center ____ _ ____ _ ____":
          return t("Center ____ _ ____ _ ____");
        case "Center (.5x) ___ _ ___ _":
          return t("Center (.5x) ___ _ ___ _");
        case "Center (2x) ________  __  ________":
          return t("Center (2x) ________  __  ________");
        case "Dash dot __ . __ . __ .":
          return t("Dash dot __ . __ . __ .");
        case "Dash dot (.5x) _._._._.":
          return t("Dash dot (.5x) _._._._.");
        case "Dashed __ __ __ __":
          return t("Dashed __ __ __ __");
        case "Dashed (.5x) _ _ _ _ _":
          return t("Dashed (.5x) _ _ _ _ _");
        case "Dashed (2x) ____  ____  ____":
          return t("Dashed (2x) ____  ____  ____");
        case "Divide ____ . . ____ . .":
          return t("Divide ____ . . ____ . .");
        case "Dot . . . . . . . .":
          return t("Dot . . . . . . . .");
        case "Dot (.5x) ........":
          return t("Dot (.5x) ........");
        case "Hidden __ __ __ __":
          return t("Hidden __ __ __ __");
        case "Hidden (.5x) _ _ _ _ _":
          return t("Hidden (.5x) _ _ _ _ _");
        case "Hidden (2x) ____ ____ ____":
          return t("Hidden (2x) ____ ____ ____");
        case "Phantom ______  __  __  ______":
          return t("Phantom ______  __  __  ______");
        case "Phantom (.5x) ___ _ _ ___":
          return t("Phantom (.5x) ___ _ _ ___");
        case "Fenceline circle ----0-----0----":
          return t("Fenceline circle ----0-----0----");
        default:
          return description;
      }
    },
  };
}
