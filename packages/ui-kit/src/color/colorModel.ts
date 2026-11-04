/*
 * Colour model of the colour picker (R-39). Pure functions, no DOM.
 *
 * The drawing colour value is one of four kinds:
 *  - `index`   a slot (1 to 255) of the CAD index palette, generated below from its published structure;
 *  - `rgb`     a true colour;
 *  - `bylayer` follows the layer;
 *  - `byblock` follows the block the object is inserted in.
 */

export type ColorValue =
  | { readonly kind: "index"; readonly index: number }
  | { readonly kind: "rgb"; readonly r: number; readonly g: number; readonly b: number }
  | { readonly kind: "bylayer" }
  | { readonly kind: "byblock" };

export interface Rgb {
  readonly r: number;
  readonly g: number;
  readonly b: number;
}

export const BY_LAYER: ColorValue = { kind: "bylayer" };
export const BY_BLOCK: ColorValue = { kind: "byblock" };

/** Slots 1 to 255 exist; 0 is not a colour in this model. */
export const INDEX_COLOR_COUNT = 255;

/** Number of hues (15 degrees apart) in the generated range, and variants per hue. */
export const INDEX_HUES = 24;
export const INDEX_VARIANTS = 10;
/** First slot of the generated range (10 to 249); 250 to 255 are the greys. */
export const INDEX_GENERATED_FIRST = 10;
export const INDEX_GREY_FIRST = 250;

/** Slots 1 to 9: the named standard colours. */
const STANDARD: readonly Rgb[] = [
  { r: 255, g: 0, b: 0 },
  { r: 255, g: 255, b: 0 },
  { r: 0, g: 255, b: 0 },
  { r: 0, g: 255, b: 255 },
  { r: 0, g: 0, b: 255 },
  { r: 255, g: 0, b: 255 },
  { r: 255, g: 255, b: 255 },
  { r: 128, g: 128, b: 128 },
  { r: 192, g: 192, b: 192 },
];

/** Slots 250 to 255: the grey ramp. */
const GREYS: readonly number[] = [0x33, 0x50, 0x69, 0x82, 0xbe, 0xff];

/** Brightness of the five tones of a hue (slots 10+10k, +2, +4, +6, +8); odd slots use half saturation. */
const TONES: readonly number[] = [1, 0.65, 0.5, 0.3, 0.15];

const clampByte = (n: number): number => (Number.isFinite(n) ? Math.min(255, Math.max(0, Math.round(n))) : 0);

/** HSV to RGB with the truncating arithmetic the index palette is defined with. */
function hsvToRgbTruncated(hue: number, saturation: number, value: number): Rgb {
  const peak = Math.floor(255 * value);
  const floorOf = Math.floor(peak * (1 - saturation));
  const sector = Math.floor(hue / 60) % 6;
  const fraction = hue / 60 - Math.floor(hue / 60);
  const rising = Math.floor(floorOf + (peak - floorOf) * fraction);
  const falling = Math.floor(peak - (peak - floorOf) * fraction);
  switch (sector) {
    case 0:
      return { r: peak, g: rising, b: floorOf };
    case 1:
      return { r: falling, g: peak, b: floorOf };
    case 2:
      return { r: floorOf, g: peak, b: rising };
    case 3:
      return { r: floorOf, g: falling, b: peak };
    case 4:
      return { r: rising, g: floorOf, b: peak };
    default:
      return { r: peak, g: floorOf, b: falling };
  }
}

function buildIndexTable(): readonly Rgb[] {
  const table: Rgb[] = [{ r: 0, g: 0, b: 0 }, ...STANDARD];
  for (let slot = 10; slot <= 249; slot += 1) {
    const group = Math.floor((slot - INDEX_GENERATED_FIRST) / INDEX_VARIANTS);
    const within = (slot - INDEX_GENERATED_FIRST) % INDEX_VARIANTS;
    const tone = TONES[Math.floor(within / 2)] ?? 1;
    table[slot] = hsvToRgbTruncated(group * 15, within % 2 === 0 ? 1 : 0.5, tone);
  }
  for (let i = 0; i < GREYS.length; i += 1) {
    const level = GREYS[i] ?? 0;
    table[INDEX_GREY_FIRST + i] = { r: level, g: level, b: level };
  }
  return table;
}

const INDEX_TABLE = buildIndexTable();

/** Whether `index` is an integer in 1 to 255. */
export function isIndexColor(index: number): boolean {
  return Number.isInteger(index) && index >= 1 && index <= INDEX_COLOR_COUNT;
}

/** The RGB of an index slot; an out-of-range slot answers with the standard white (slot 7). */
export function indexColorRgb(index: number): Rgb {
  return INDEX_TABLE[isIndexColor(index) ? index : 7] ?? { r: 255, g: 255, b: 255 };
}

/** The slot at (hue group 0 to 23, variant 0 to 9) of the generated range. */
export function generatedIndex(group: number, variant: number): number {
  return INDEX_GENERATED_FIRST + group * INDEX_VARIANTS + variant;
}

/** Rows of slots for the picker's index grid with `columns` hue columns (24, 12, 8, 6, 4, 3, 2 or 1). */
export function indexGridRows(columns: number): number[][] {
  const cols = [24, 12, 8, 6, 4, 3, 2, 1].includes(columns) ? columns : 24;
  const blocks = INDEX_HUES / cols;
  const rows: number[][] = [];
  for (let block = 0; block < blocks; block += 1) {
    for (let variant = 0; variant < INDEX_VARIANTS; variant += 1) {
      rows.push(Array.from({ length: cols }, (_, col) => generatedIndex(block * cols + col, variant)));
    }
  }
  return rows;
}

export const INDEX_STANDARD_ROW: readonly number[] = [1, 2, 3, 4, 5, 6, 7, 8, 9];
export const INDEX_GREY_ROW: readonly number[] = [250, 251, 252, 253, 254, 255];

/* ---------------------------------------------------------------- conversions */

export function rgbToHex(rgb: Rgb): string {
  const part = (n: number) => clampByte(n).toString(16).padStart(2, "0");
  return `#${part(rgb.r)}${part(rgb.g)}${part(rgb.b)}`.toUpperCase();
}

/** Parses `#RGB`, `#RRGGBB`, with or without the `#`; `null` when it is not a colour. */
export function parseHex(text: string): Rgb | null {
  const match = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(text.trim());
  const digits = match?.[1];
  if (digits === undefined) return null;
  const full =
    digits.length === 3
      ? digits
          .split("")
          .map((c) => c + c)
          .join("")
      : digits;
  return {
    r: Number.parseInt(full.slice(0, 2), 16),
    g: Number.parseInt(full.slice(2, 4), 16),
    b: Number.parseInt(full.slice(4, 6), 16),
  };
}

export interface Hsv {
  /** 0 to 360 (360 is never returned). */
  h: number;
  /** 0 to 1. */
  s: number;
  /** 0 to 1. */
  v: number;
}

export interface Hsl {
  h: number;
  /** 0 to 1. */
  s: number;
  /** 0 to 1. */
  l: number;
}

export function rgbToHsv({ r, g, b }: Rgb): Hsv {
  const red = clampByte(r) / 255;
  const green = clampByte(g) / 255;
  const blue = clampByte(b) / 255;
  const max = Math.max(red, green, blue);
  const delta = max - Math.min(red, green, blue);
  let h = 0;
  if (delta > 0) {
    if (max === red) h = ((green - blue) / delta) % 6;
    else if (max === green) h = (blue - red) / delta + 2;
    else h = (red - green) / delta + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return { h: h % 360, s: max === 0 ? 0 : delta / max, v: max };
}

export function hsvToRgb({ h, s, v }: Hsv): Rgb {
  const hue = (((h % 360) + 360) % 360) / 60;
  const sat = Math.min(1, Math.max(0, s));
  const val = Math.min(1, Math.max(0, v));
  const channel = (n: number) => {
    const k = (n + hue) % 6;
    return val - val * sat * Math.max(0, Math.min(k, 4 - k, 1));
  };
  return { r: clampByte(channel(5) * 255), g: clampByte(channel(3) * 255), b: clampByte(channel(1) * 255) };
}

export function rgbToHsl(rgb: Rgb): Hsl {
  const { h, s: sv, v } = rgbToHsv(rgb);
  const l = v * (1 - sv / 2);
  const s = l === 0 || l === 1 ? 0 : (v - l) / Math.min(l, 1 - l);
  return { h, s, l };
}

export function hslToRgb({ h, s, l }: Hsl): Rgb {
  const sat = Math.min(1, Math.max(0, s));
  const light = Math.min(1, Math.max(0, l));
  const v = light + sat * Math.min(light, 1 - light);
  return hsvToRgb({ h, s: v === 0 ? 0 : 2 * (1 - light / v), v });
}

/* ---------------------------------------------------------------- value helpers */

/** A true colour value (channels are clamped to whole bytes). */
export function rgbColor(rgb: Rgb): ColorValue {
  return { kind: "rgb", r: clampByte(rgb.r), g: clampByte(rgb.g), b: clampByte(rgb.b) };
}

export function indexColor(index: number): ColorValue {
  return { kind: "index", index: isIndexColor(index) ? index : 7 };
}

export function colorsEqual(a: ColorValue, b: ColorValue): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === "index" && b.kind === "index") return a.index === b.index;
  if (a.kind === "rgb" && b.kind === "rgb") return a.r === b.r && a.g === b.g && a.b === b.b;
  return true;
}

/** The RGB a value displays as; ByLayer and ByBlock use `resolved` (the layer or block colour) or `null`. */
export function colorToRgb(value: ColorValue, resolved?: ColorValue): Rgb | null {
  switch (value.kind) {
    case "index":
      return indexColorRgb(value.index);
    case "rgb":
      return { r: value.r, g: value.g, b: value.b };
    default:
      return resolved === undefined || resolved.kind === "bylayer" || resolved.kind === "byblock"
        ? null
        : colorToRgb(resolved);
  }
}

/** A CSS colour for a swatch, or `null` when the value is logical and nothing resolves it. */
export function colorToCss(value: ColorValue, resolved?: ColorValue): string | null {
  const rgb = colorToRgb(value, resolved);
  return rgb === null ? null : rgbToHex(rgb);
}

/** Black or white, whichever reads better on `rgb` (WCAG relative luminance). */
export function readableOn(rgb: Rgb): "#000000" | "#ffffff" {
  const lin = (n: number) => {
    const c = clampByte(n) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  const luminance = 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
  return luminance > 0.179 ? "#000000" : "#ffffff";
}

/** Whether `value` is a well-formed colour value (hostile input from a saved layout, for example). */
export function isColorValue(value: unknown): value is ColorValue {
  if (typeof value !== "object" || value === null) return false;
  const { kind, index, r, g, b } = value as {
    kind?: unknown;
    index?: unknown;
    r?: unknown;
    g?: unknown;
    b?: unknown;
  };
  const byte = (n: unknown) => typeof n === "number" && Number.isInteger(n) && n >= 0 && n <= 255;
  switch (kind) {
    case "bylayer":
    case "byblock":
      return true;
    case "index":
      return typeof index === "number" && isIndexColor(index);
    case "rgb":
      return byte(r) && byte(g) && byte(b);
    default:
      return false;
  }
}

/* ---------------------------------------------------------------- names */

/** Translatable colour names; the picker passes the catalog's strings, these are the English fallbacks. */
export interface ColorNames {
  red: string;
  yellow: string;
  green: string;
  cyan: string;
  blue: string;
  magenta: string;
  white: string;
  darkGrey: string;
  lightGrey: string;
}

export const DEFAULT_COLOR_NAMES: ColorNames = {
  red: "Red",
  yellow: "Yellow",
  green: "Green",
  cyan: "Cyan",
  blue: "Blue",
  magenta: "Magenta",
  white: "White",
  darkGrey: "Dark grey",
  lightGrey: "Light grey",
};

/** The name of index slots 1 to 9, or `null` for the rest (they are described by number). */
export function standardColorName(index: number, names: ColorNames = DEFAULT_COLOR_NAMES): string | null {
  switch (index) {
    case 1:
      return names.red;
    case 2:
      return names.yellow;
    case 3:
      return names.green;
    case 4:
      return names.cyan;
    case 5:
      return names.blue;
    case 6:
      return names.magenta;
    case 7:
      return names.white;
    case 8:
      return names.darkGrey;
    case 9:
      return names.lightGrey;
    default:
      return null;
  }
}
