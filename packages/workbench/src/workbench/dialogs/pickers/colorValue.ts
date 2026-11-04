import type { ColorInfo } from "@bidcad/engine-client";
import { type ColorValue, parseHex, rgbColor } from "@bidcad/ui-kit";
import { hexFromRgb } from "./colors.ts";

/** The engine's colour as the colour picker's value (an unreadable true colour falls back to index 7). */
export function toColorValue(color: ColorInfo): ColorValue {
  switch (color.kind) {
    case "byLayer":
      return { kind: "bylayer" };
    case "byBlock":
      return { kind: "byblock" };
    case "index":
      return { kind: "index", index: color.value };
    case "rgb": {
      const rgb = parseHex(color.value);
      return rgb === null ? { kind: "index", index: 7 } : rgbColor(rgb);
    }
  }
}

/** The colour picker's value as the engine's colour (the form every dialog and command here uses). */
export function fromColorValue(value: ColorValue): ColorInfo {
  switch (value.kind) {
    case "bylayer":
      return { kind: "byLayer" };
    case "byblock":
      return { kind: "byBlock" };
    case "index":
      return { kind: "index", value: value.index };
    case "rgb":
      return { kind: "rgb", value: hexFromRgb(value.r, value.g, value.b) };
  }
}

/** What a ByLayer or ByBlock colour resolved to (`#rrggbb` from the engine), as the picker's value; `undefined` when unknown. */
export function toResolvedValue(rgb: string | null | undefined): ColorValue | undefined {
  if (typeof rgb !== "string") return undefined;
  const parsed = parseHex(rgb);
  return parsed === null ? undefined : rgbColor(parsed);
}
