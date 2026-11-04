import type { I18n } from "@bidcad/i18n";
import type { ColorPickerLabels } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";

const cache = new WeakMap<I18n, ColorPickerLabels>();

/** Every string of the colour picker in the language of `i18n`, built once per translator. */
export function colorPickerLabels(i18n: I18n): ColorPickerLabels {
  const cached = cache.get(i18n);
  if (cached !== undefined) return cached;
  const { t } = i18n;
  const labels: ColorPickerLabels = {
    title: t("Color"),
    indexTab: t("Index Color"),
    trueColorTab: t("True Color"),
    byLayer: t("ByLayer"),
    byBlock: t("ByBlock"),
    logical: t("Logical colors"),
    recent: t("Recent colors"),
    eyedropper: t("Pick a color from the screen"),
    standardColors: t("Standard colors"),
    greys: t("Grays"),
    allColors: t("All index colors"),
    indexGrid: t("Index colors"),
    indexNumber: t("Index"),
    indexColor: t("Index {n}"),
    trueColor: t("Red {r}, green {g}, blue {b} ({hex})"),
    red: t("Red"),
    green: t("Green"),
    blue: t("Blue"),
    hue: t("Hue"),
    saturation: t("Saturation"),
    lightness: t("Lightness"),
    hex: t("Hex"),
    saturationBrightness: t("Saturation and brightness"),
    hueSlider: t("Hue"),
    saturationBrightnessValue: t("Saturation {s} %, brightness {v} %"),
    hueValue: t("{h} degrees"),
    names: {
      red: t("Red"),
      yellow: t("Yellow"),
      green: t("Green"),
      cyan: t("Cyan"),
      blue: t("Blue"),
      magenta: t("Magenta"),
      white: t("White"),
      darkGrey: t("Dark gray"),
      lightGrey: t("Light gray"),
    },
  };
  cache.set(i18n, labels);
  return labels;
}

/** The picker's strings for the language in force: the same object while the translator does not change. */
export function useColorPickerLabels(): ColorPickerLabels {
  return colorPickerLabels(useI18n());
}
