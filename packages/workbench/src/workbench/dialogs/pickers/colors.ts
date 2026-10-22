import type { ColorInfo, JsonValue } from "@bidcad/engine-client";

/** A colour as a command parameter: an ACI index, `#rrggbb`, or the names `ByLayer` and `ByBlock`. */
export function colorParam(color: ColorInfo): JsonValue {
  switch (color.kind) {
    case "byLayer":
      return "ByLayer";
    case "byBlock":
      return "ByBlock";
    case "index":
      return color.value;
    case "rgb":
      return color.value;
  }
}

/** Two colours are the same choice. */
export function sameColor(a: ColorInfo, b: ColorInfo): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === "index" && b.kind === "index") return a.value === b.value;
  if (a.kind === "rgb" && b.kind === "rgb") return a.value.toLowerCase() === b.value.toLowerCase();
  return true;
}

/** The colours the engine gives names: indexes 1 to 7. */
export const NAMED_INDEXES = [1, 2, 3, 4, 5, 6, 7] as const;

/** The first row of the index palette: the nine standard colours. */
export const STANDARD_INDEXES: readonly number[] = [1, 2, 3, 4, 5, 6, 7, 8, 9];

/** The grays at the end of the palette. */
export const GRAY_INDEXES: readonly number[] = [250, 251, 252, 253, 254, 255];

/** The 240 colours of the main palette: 24 hues in columns, 10 shades down (even rows first, then odd). */
export function paletteRows(): readonly (readonly number[])[] {
  const rows: number[][] = [];
  for (const step of [0, 2, 4, 6, 8, 1, 3, 5, 7, 9]) {
    rows.push(Array.from({ length: 24 }, (_, hue) => 10 + hue * 10 + step));
  }
  return rows;
}

/** `#rrggbb` from three 0-255 components. */
export function hexFromRgb(r: number, g: number, b: number): string {
  const part = (v: number) =>
    Math.min(255, Math.max(0, Math.round(v)))
      .toString(16)
      .padStart(2, "0");
  return `#${part(r)}${part(g)}${part(b)}`;
}

/** The components of `#rrggbb`, or `null` for any other text. */
export function rgbFromHex(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (m === null) return null;
  return [
    Number.parseInt(m[1] ?? "0", 16),
    Number.parseInt(m[2] ?? "0", 16),
    Number.parseInt(m[3] ?? "0", 16),
  ];
}
