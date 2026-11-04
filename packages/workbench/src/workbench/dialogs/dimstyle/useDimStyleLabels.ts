import type { SelectOption } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";
import { localizeDecimals } from "../../units/locale.ts";

/** The words of the dimension style lists (every one a literal `t()` call, so the catalogs can find it). */
export function useDimStyleLabels() {
  const { t, locale } = useI18n();
  const precision: SelectOption[] = Array.from({ length: 9 }, (_, n) => ({
    value: String(n),
    label: localizeDecimals((0).toFixed(n), locale),
  }));
  return {
    precision,
    arrowheads: {
      closedFilled: t("Closed filled"),
      closedBlank: t("Closed blank"),
      closed: t("Closed"),
      dot: t("Dot"),
      dotSmall: t("Dot small"),
      dotBlank: t("Dot blank"),
      origin: t("Origin indicator"),
      origin2: t("Origin indicator 2"),
      open: t("Open"),
      open90: t("Right angle"),
      open30: t("Open 30"),
      oblique: t("Oblique"),
      archTick: t("Architectural tick"),
      small: t("Small"),
      boxFilled: t("Box filled"),
      boxBlank: t("Box"),
      datumFilled: t("Datum triangle filled"),
      datumBlank: t("Datum triangle"),
      integral: t("Integral"),
      none: t("None"),
    } as Readonly<Record<string, string>>,
    arcSymbol: [
      { value: "0", label: t("Before the dimension text") },
      { value: "1", label: t("Above the dimension text") },
      { value: "2", label: t("None") },
    ] satisfies SelectOption[],
    textVertical: [
      { value: "0", label: t("Centered") },
      { value: "1", label: t("Above") },
      { value: "2", label: t("Outside") },
      { value: "3", label: t("JIS") },
    ] satisfies SelectOption[],
    textHorizontal: [
      { value: "0", label: t("At center of extension lines") },
      { value: "1", label: t("At first extension line") },
      { value: "2", label: t("At second extension line") },
      { value: "3", label: t("Over first extension line") },
      { value: "4", label: t("Over second extension line") },
    ] satisfies SelectOption[],
    fit: [
      { value: "0", label: t("Both text and arrows") },
      { value: "1", label: t("Arrows first") },
      { value: "2", label: t("Text first") },
      { value: "3", label: t("Either text or arrows, the best fit") },
    ] satisfies SelectOption[],
    textMove: [
      { value: "0", label: t("Beside the dimension line") },
      { value: "1", label: t("Over the dimension line, with a leader") },
      { value: "2", label: t("Over the dimension line, without a leader") },
    ] satisfies SelectOption[],
    linearUnit: [
      { value: "1", label: t("Scientific") },
      { value: "2", label: t("Decimal") },
      { value: "3", label: t("Engineering") },
      { value: "4", label: t("Architectural") },
      { value: "5", label: t("Fractional") },
      { value: "6", label: t("Decimal (alternate)") },
    ] satisfies SelectOption[],
    angularUnit: [
      { value: "0", label: t("Decimal degrees") },
      { value: "1", label: t("Degrees/minutes/seconds") },
      { value: "2", label: t("Gradians") },
      { value: "3", label: t("Radians") },
    ] satisfies SelectOption[],
    toleranceMethod: [
      { value: "none", label: t("None") },
      { value: "symmetrical", label: t("Symmetrical") },
      { value: "deviation", label: t("Deviation") },
      { value: "limits", label: t("Limits") },
    ] satisfies SelectOption[],
    toleranceJustify: [
      { value: "0", label: t("Bottom") },
      { value: "1", label: t("Middle") },
      { value: "2", label: t("Top") },
    ] satisfies SelectOption[],
  };
}
