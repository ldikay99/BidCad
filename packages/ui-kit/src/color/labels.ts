import {
  type ColorNames,
  type ColorValue,
  DEFAULT_COLOR_NAMES,
  rgbToHex,
  standardColorName,
} from "./colorModel.ts";

/**
 * Every visible and spoken string of the colour picker. The workbench passes its catalog's translations;
 * these English strings are the fallbacks. Templates use `{n}`, `{r}`, `{g}`, `{b}` and `{hex}`.
 */
export interface ColorPickerLabels {
  /** Accessible name of the picker and title of the popover or sheet. */
  title: string;
  indexTab: string;
  trueColorTab: string;
  byLayer: string;
  byBlock: string;
  /** Group name of the ByLayer / ByBlock buttons. */
  logical: string;
  recent: string;
  eyedropper: string;
  standardColors: string;
  greys: string;
  allColors: string;
  /** Accessible name of the index grid. */
  indexGrid: string;
  indexNumber: string;
  /** Template for index colours, for example "Index {n}". */
  indexColor: string;
  /** Template for true colours, for example "Red {r}, green {g}, blue {b} ({hex})". */
  trueColor: string;
  red: string;
  green: string;
  blue: string;
  hue: string;
  saturation: string;
  lightness: string;
  hex: string;
  saturationBrightness: string;
  hueSlider: string;
  /** Template of the spoken value of the 2D area, for example "Saturation {s} %, brightness {v} %". */
  saturationBrightnessValue: string;
  /** Template of the spoken value of the hue slider, for example "{h} degrees". */
  hueValue: string;
  names: ColorNames;
}

export const DEFAULT_COLOR_PICKER_LABELS: ColorPickerLabels = {
  title: "Colour",
  indexTab: "Index colour",
  trueColorTab: "True colour",
  byLayer: "ByLayer",
  byBlock: "ByBlock",
  logical: "Logical colours",
  recent: "Recent colours",
  eyedropper: "Pick a colour from the screen",
  standardColors: "Standard colours",
  greys: "Greys",
  allColors: "All index colours",
  indexGrid: "Index colours",
  indexNumber: "Index",
  indexColor: "Index {n}",
  trueColor: "Red {r}, green {g}, blue {b} ({hex})",
  red: "Red",
  green: "Green",
  blue: "Blue",
  hue: "Hue",
  saturation: "Saturation",
  lightness: "Lightness",
  hex: "Hex",
  saturationBrightness: "Saturation and brightness",
  hueSlider: "Hue",
  saturationBrightnessValue: "Saturation {s} %, brightness {v} %",
  hueValue: "{h} degrees",
  names: DEFAULT_COLOR_NAMES,
};

/** Fills the defaults of a partial label set. */
export function resolveLabels(labels?: Partial<ColorPickerLabels>): ColorPickerLabels {
  if (labels === undefined) return DEFAULT_COLOR_PICKER_LABELS;
  return {
    ...DEFAULT_COLOR_PICKER_LABELS,
    ...labels,
    names: { ...DEFAULT_COLOR_NAMES, ...labels.names },
  };
}

export function fill(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (whole, key: string) => {
    const value = values[key];
    return value === undefined ? whole : String(value);
  });
}

/** A spoken description of an index slot: "Index 1, Red" for the named ones, "Index 20" for the rest. */
export function describeIndex(index: number, labels: ColorPickerLabels): string {
  const base = fill(labels.indexColor, { n: index });
  const name = standardColorName(index, labels.names);
  return name === null ? base : `${base}, ${name}`;
}

/** A spoken description of any colour value, used as the accessible name of swatches. */
export function describeColor(value: ColorValue, labels: ColorPickerLabels): string {
  switch (value.kind) {
    case "index":
      return describeIndex(value.index, labels);
    case "rgb":
      return fill(labels.trueColor, { r: value.r, g: value.g, b: value.b, hex: rgbToHex(value) });
    case "bylayer":
      return labels.byLayer;
    case "byblock":
      return labels.byBlock;
  }
}
