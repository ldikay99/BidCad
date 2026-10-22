import { useI18n } from "../../i18n/index.ts";

/**
 * The object snap modes: their OSMODE bit and the word that makes the next point use only that mode
 * (typed at a point prompt, as `_endpoint` or `END`). The bits and words are the engine's.
 */
export interface SnapMode {
  readonly id: string;
  /** The OSMODE bit. */
  readonly bit: number;
  /** The one-shot override as the engine reads it (`_` keeps it English whatever the language). */
  readonly word: string;
}

export const SNAP_MODES: readonly SnapMode[] = [
  { id: "endpoint", bit: 1, word: "_endpoint" },
  { id: "midpoint", bit: 2, word: "_midpoint" },
  { id: "center", bit: 4, word: "_center" },
  { id: "geometricCenter", bit: 1024, word: "_gcenter" },
  { id: "node", bit: 8, word: "_node" },
  { id: "quadrant", bit: 16, word: "_quadrant" },
  { id: "intersection", bit: 32, word: "_intersection" },
  { id: "extension", bit: 4096, word: "_extension" },
  { id: "insertion", bit: 64, word: "_insertion" },
  { id: "perpendicular", bit: 128, word: "_perpendicular" },
  { id: "tangent", bit: 256, word: "_tangent" },
  { id: "nearest", bit: 512, word: "_nearest" },
  { id: "apparent", bit: 2048, word: "_apparent" },
  { id: "parallel", bit: 8192, word: "_parallel" },
];

/** OSMODE bit: running object snaps are switched off (F3), the modes below stay chosen. */
export const OSNAP_OFF_BIT = 16384;
/** Every mode bit of OSMODE (without the off switch). */
export const ALL_SNAP_BITS = SNAP_MODES.reduce((all, mode) => all | mode.bit, 0);
/** The word that turns object snap off for the next point only. */
export const SNAP_NONE_WORD = "_none";

/** The names of the snap modes in the language in force, by mode id. */
export function useSnapModeLabels(): Readonly<Record<string, string>> {
  const { t } = useI18n();
  return {
    endpoint: t("Endpoint"),
    midpoint: t("Midpoint"),
    center: t("Center"),
    geometricCenter: t("Geometric Center"),
    node: t("Node"),
    quadrant: t("Quadrant"),
    intersection: t("Intersection"),
    extension: t("Extension"),
    insertion: t("Insertion"),
    perpendicular: t("Perpendicular"),
    tangent: t("Tangent"),
    nearest: t("Nearest"),
    apparent: t("Apparent Intersection"),
    parallel: t("Parallel"),
  };
}
