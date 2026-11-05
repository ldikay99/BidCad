import type { useI18n } from "../../../i18n/index.ts";
import {
  NO_DEVICE,
  NO_STYLE_TABLE,
  type Page,
  type PlotArea,
  plotAreaOf,
  ratioFromScale,
  standardPaperOf,
  type UnitContext,
} from "./model.ts";

type Translate = ReturnType<typeof useI18n>["t"];

/** What a plot area is called. */
export function plotAreaLabel(area: PlotArea, t: Translate): string {
  switch (area) {
    case "layout":
      return t("Layout");
    case "extents":
      return t("Extents");
    case "display":
      return t("Display");
    case "limits":
      return t("Limits");
    case "window":
      return t("Window");
  }
}

/** A short description of a page setup, for the list and the Plot dialog. */
export function describePage(page: Page, units: UnitContext, t: Translate): string {
  const std = standardPaperOf(page.widthMm, page.heightMm);
  const w = Math.min(page.widthMm, page.heightMm);
  const h = Math.max(page.widthMm, page.heightMm);
  const paper =
    std === undefined
      ? t("{w} x {h} mm", { w: Math.round(w * 10) / 10, h: Math.round(h * 10) / 10 })
      : std.value;
  const parts = [
    page.device === NO_DEVICE ? t("No plotter") : page.device,
    `${paper} ${page.landscape ? t("landscape") : t("portrait")}`,
    page.scaleToFit ? t("fit to paper") : ratioFromScale(page.scale, units),
    page.plotStyleTable.trim() === "" || page.plotStyleTable === NO_STYLE_TABLE
      ? t("no plot style table")
      : page.plotStyleTable,
  ];
  const area = plotAreaOf(page.plotArea, false);
  if (area !== "layout") parts.push(t("{area} area", { area: plotAreaLabel(area, t) }));
  if (page.upsideDown) parts.push(t("upside down"));
  return parts.join(" · ");
}
