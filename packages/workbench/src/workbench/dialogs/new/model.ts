import type { NewDrawingSetup } from "../../../engine/index.ts";

/** The unit systems a new drawing can start in. */
export type NewUnits = "metric" | "imperial";

/**
 * Regions whose drawings are customarily in inches (the engine's own rule: the countries of the US
 * measurement system and the US territories). Every other region is metric.
 */
const IMPERIAL_REGIONS = new Set(["US", "LR", "MM", "PR", "GU", "VI", "AS", "MP", "UM"]);

/** The region subtag of a locale tag (`GB` in `en-GB`), upper case, or `""` when it has none. */
function regionOf(tag: string): string {
  const parts = tag.split(/[-_]/).slice(1);
  return (parts.find((part) => /^([A-Za-z]{2}|\d{3})$/.test(part)) ?? "").toUpperCase();
}

/** The units the person's region drafts in: what the dialog offers first (the engine applies the same rule). */
export function unitsForLocale(locale: string): NewUnits {
  const region = regionOf(locale);
  if (region === "") return /^en$/i.test(locale.trim()) ? "imperial" : "metric";
  return IMPERIAL_REGIONS.has(region) ? "imperial" : "metric";
}

/** Drawing scales offered for both unit systems (paper : drawing). */
export const RATIO_SCALES: readonly string[] = [
  "1:1",
  "1:2",
  "1:5",
  "1:10",
  "1:20",
  "1:25",
  "1:50",
  "1:100",
  "1:200",
  "1:500",
  "1:1000",
  "2:1",
  "5:1",
  "10:1",
];

/** The architectural scales an imperial drawing adds (names the engine's scale list knows). */
export const ARCHITECTURAL_SCALES: readonly string[] = [
  '1/8" = 1\'-0"',
  '3/16" = 1\'-0"',
  '1/4" = 1\'-0"',
  '3/8" = 1\'-0"',
  '1/2" = 1\'-0"',
  '3/4" = 1\'-0"',
  '1" = 1\'-0"',
];

/** The scales to choose from for a unit system. */
export function scalesFor(units: NewUnits): readonly string[] {
  return units === "imperial" ? [...RATIO_SCALES, ...ARCHITECTURAL_SCALES] : RATIO_SCALES;
}

/** A paper offered by the dialog: the engine's name for it, and how it reads. */
export interface PaperChoice {
  /** The paper name `new` (and `pagesetup`) takes. */
  value: string;
  label: string;
  /** Which unit system customarily uses it. */
  units: NewUnits;
}

export const PAPERS: readonly PaperChoice[] = [
  { value: "A4", label: "A4 (210 x 297 mm)", units: "metric" },
  { value: "A3", label: "A3 (297 x 420 mm)", units: "metric" },
  { value: "A2", label: "A2 (420 x 594 mm)", units: "metric" },
  { value: "A1", label: "A1 (594 x 841 mm)", units: "metric" },
  { value: "A0", label: "A0 (841 x 1189 mm)", units: "metric" },
  { value: "Letter", label: 'Letter (8.5 x 11")', units: "imperial" },
  { value: "Legal", label: 'Legal (8.5 x 14")', units: "imperial" },
  { value: "ANSI B", label: 'ANSI B (11 x 17")', units: "imperial" },
  { value: "ANSI C", label: 'ANSI C (17 x 22")', units: "imperial" },
  { value: "ANSI D", label: 'ANSI D (22 x 34")', units: "imperial" },
];

/** What the dialog edits. */
export interface NewDrawingValues {
  units: NewUnits;
  scale: string;
  /** A ratio typed in the "Other scale" field; it wins over the list when it is filled in. */
  customScale: string;
  /** A paper's `value`, or `default` for the sheets the engine makes. */
  paper: string;
}

export const DEFAULT_PAPER = "default";

/** The dialog's opening values: the person's region, 1:1, the engine's default sheets. */
export function initialValues(locale: string): NewDrawingValues {
  return { units: unitsForLocale(locale), scale: "1:1", customScale: "", paper: DEFAULT_PAPER };
}

/** A drawing scale typed by hand: `1:75`, `2:1`, `1 : 12.5`. */
export function validRatio(text: string): boolean {
  return (
    /^\s*\d+(\.\d+)?\s*:\s*\d+(\.\d+)?\s*$/.test(text) && !/^\s*0+(\.0+)?\s*:|:\s*0+(\.0+)?\s*$/.test(text)
  );
}

/**
 * The setup the values stand for: everything goes to the engine's `new` in one call (the paper of the
 * sheets included, not a page setup afterwards), so the new drawing starts with nothing to save.
 */
export function setupFrom(values: NewDrawingValues): NewDrawingSetup {
  const custom = values.customScale.trim();
  const scale = custom === "" ? values.scale : custom.replace(/\s+/g, "");
  return {
    units: values.units,
    scale,
    ...(values.paper === DEFAULT_PAPER ? {} : { paper: values.paper }),
  };
}
