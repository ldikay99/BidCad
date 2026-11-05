import { useI18n } from "../../../i18n/index.ts";

/** The words of the view and viewport dialogs (every one a literal `t()` call, so the catalogs can find it). */
export function useViewLabels(): {
  space: (space: string) => string;
  arrangement: (id: string) => string;
} {
  const { t } = useI18n();
  return {
    space: (space) => {
      if (space === "Model") return t("Model space");
      if (space === "Paper space") return t("Paper space");
      return space;
    },
    arrangement: (id) => {
      switch (id) {
        case "single":
          return t("Single");
        case "two-vertical":
          return t("Two, side by side");
        case "two-horizontal":
          return t("Two, stacked");
        case "three-right":
          return t("Three, large on the right");
        case "three-left":
          return t("Three, large on the left");
        case "three-above":
          return t("Three, large above");
        case "three-below":
          return t("Three, large below");
        case "three-vertical":
          return t("Three, side by side");
        case "three-horizontal":
          return t("Three, stacked");
        case "four":
          return t("Four, equal");
        default:
          return id;
      }
    },
  };
}
