import { useI18n } from "../../../i18n/index.ts";
import type { GroupKey, StandardGroup } from "./groups.ts";

/** The friendly name of a group, translated; a prefix group is called by its prefix. */
export function useGroupLabel(): (key: GroupKey, prefix: string | null) => string {
  const { t } = useI18n();
  const words: Readonly<Record<StandardGroup, string>> = {
    architecture: t("Architecture"),
    notes: t("Notes"),
    structure: t("Structure"),
    electrical: t("Electrical"),
    plumbing: t("Plumbing"),
    mechanical: t("Mechanical"),
    fire: t("Fire protection"),
    telecom: t("Telecommunications"),
    interiors: t("Interiors"),
    site: t("Site & planting"),
    general: t("General"),
    model3d: t("3D model"),
    other: t("Other"),
  };
  return (key, prefix) => {
    // One letter alone reads as a typo; with its dash it reads as the start of the names.
    if (prefix !== null) return prefix.length === 1 ? `${prefix}-` : prefix;
    return words[key as StandardGroup];
  };
}
