import type { ColorInfo } from "@bidcad/engine-client";

/*
 * Display helpers shared by the layers and the properties palettes. They only turn the engine's values
 * into something to look at (a swatch colour, a name, a number of millimetres); what a value means is
 * the engine's business.
 */

/** The colour names of the first seven indexes, as typed at the command line. */
const ACI_NAMES = ["", "Red", "Yellow", "Green", "Cyan", "Blue", "Magenta", "White"] as const;

const ACI_BASIC: Readonly<Record<number, string>> = {
  1: "#ff0000",
  2: "#ffff00",
  3: "#00ff00",
  4: "#00ffff",
  5: "#0000ff",
  6: "#ff00ff",
  8: "#808080",
  9: "#c0c0c0",
  250: "#333333",
  251: "#505050",
  252: "#696969",
  253: "#828282",
  254: "#bebebe",
  255: "#ffffff",
};

function hsv(hue: number, saturation: number, value: number): string {
  const c = value * saturation;
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = value - c;
  const [r, g, b] =
    hue < 60
      ? [c, x, 0]
      : hue < 120
        ? [x, c, 0]
        : hue < 180
          ? [0, c, x]
          : hue < 240
            ? [0, x, c]
            : hue < 300
              ? [x, 0, c]
              : [c, 0, x];
  const hex = (v: number) =>
    Math.round((v + m) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

/** `rgb` when it is the `#rrggbb` the engine resolved a colour to, else `undefined`. */
export function resolvedRgb(rgb: string | undefined | null): string | undefined {
  return typeof rgb === "string" && /^#[0-9a-f]{6}$/i.test(rgb) ? rgb : undefined;
}

/**
 * The colour to paint a swatch with, or `null` for ByLayer and ByBlock (they have none of their own).
 * `rgb` is the colour as the engine resolved it (`LayerInfo.rgb`, `EntityInfo.rgb`, `CommonProps.rgb`):
 * when present it is exact and the approximation below is not used. Without it (the colour picker's
 * palette cells, rows the engine did not describe) an index colour is approximated, and index 7 follows
 * the interface text colour, as the drawing's white/black does on the canvas.
 */
export function swatchColor(color: ColorInfo, rgb?: string | null): string | null {
  const exact = resolvedRgb(rgb);
  if (exact !== undefined) return exact;
  switch (color.kind) {
    case "byLayer":
    case "byBlock":
      return null;
    case "rgb":
      return /^#[0-9a-f]{6}$/i.test(color.value) ? color.value : null;
    case "index": {
      const index = color.value;
      if (index === 7) return "var(--bc-text)";
      const basic = ACI_BASIC[index];
      if (basic !== undefined) return basic;
      if (index < 10 || index > 249) return null;
      const position = index - 10;
      const hue = Math.floor(position / 10) * 15;
      const step = position % 10;
      return hsv(hue, step % 2 === 0 ? 1 : 0.5, [1, 0.65, 0.5, 0.3, 0.15][step >> 1] ?? 1);
    }
  }
}

/** What to call a colour: ByLayer, ByBlock, a name (indexes 1 to 7), an index or a hex value. */
export type ColorLabel =
  | { kind: "byLayer" }
  | { kind: "byBlock" }
  | { kind: "named"; name: Exclude<(typeof ACI_NAMES)[number], ""> }
  | { kind: "index"; index: number }
  | { kind: "rgb"; hex: string };

export function colorLabel(color: ColorInfo): ColorLabel {
  switch (color.kind) {
    case "byLayer":
      return { kind: "byLayer" };
    case "byBlock":
      return { kind: "byBlock" };
    case "rgb":
      return { kind: "rgb", hex: color.value };
    case "index": {
      const name = ACI_NAMES[color.value];
      return name === undefined || name === ""
        ? { kind: "index", index: color.value }
        : { kind: "named", name };
    }
  }
}

/** What a color text holds when it is sent to the engine: a name the engine parses, or an index. */
export function colorText(color: ColorInfo): string {
  switch (color.kind) {
    case "byLayer":
      return "ByLayer";
    case "byBlock":
      return "ByBlock";
    case "rgb":
      return color.value;
    case "index":
      return String(color.value);
  }
}

/** A lineweight as the engine stores it: hundredths of a millimetre, or -1 ByLayer, -2 ByBlock, -3 Default. */
export type LineweightLabel =
  | { kind: "byLayer" }
  | { kind: "byBlock" }
  | { kind: "default" }
  | { kind: "mm"; mm: number };

export function lineweightLabel(value: number): LineweightLabel {
  if (value === -1) return { kind: "byLayer" };
  if (value === -2) return { kind: "byBlock" };
  if (value < 0) return { kind: "default" };
  return { kind: "mm", mm: value / 100 };
}

/** Millimetres with the language's decimal separator (`0,25`), two decimals. */
export function formatMm(mm: number, locale: string): string {
  return new Intl.NumberFormat(locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(mm);
}

/** The standard lineweights a list offers, in millimetres (the engine accepts any value in range). */
export const STANDARD_LINEWEIGHTS_MM: readonly number[] = [
  0, 0.05, 0.09, 0.13, 0.15, 0.18, 0.2, 0.25, 0.3, 0.35, 0.4, 0.5, 0.53, 0.6, 0.7, 0.8, 0.9, 1, 1.06, 1.2,
  1.4, 1.58, 2, 2.11,
];

/** Orders layer names the way people read them: case-insensitive, digits as numbers (`2` before `10`). */
export const layerCollator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** `Layer1`, `Layer2`, … the first name no layer has (layer names ignore case). */
export function nextLayerName(existing: readonly string[]): string {
  const taken = new Set(existing.map((n) => n.toLowerCase()));
  for (let n = 1; ; n += 1) {
    const name = `Layer${n}`;
    if (!taken.has(name.toLowerCase())) return name;
  }
}
