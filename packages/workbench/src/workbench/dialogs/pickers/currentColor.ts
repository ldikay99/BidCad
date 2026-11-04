import type { ColorInfo, JsonValue } from "@bidcad/engine-client";
import { num } from "../common/json.ts";
import { hexFromRgb } from "./colors.ts";

/** The colour new objects get, from CECOLOR (an ACI number, 256 ByLayer, 0 ByBlock) and CECOLOR_RGB. */
export function currentColorFromVars(vars: Readonly<Record<string, JsonValue | undefined>>): ColorInfo {
  const rgb = vars.CECOLOR_RGB;
  if (typeof rgb === "number" && rgb > 0 && rgb <= 0xffffff) {
    return { kind: "rgb", value: hexFromRgb((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255) };
  }
  const aci = num(vars.CECOLOR, 256);
  if (aci === 0) return { kind: "byBlock" };
  if (aci >= 1 && aci <= 255) return { kind: "index", value: aci };
  return { kind: "byLayer" };
}
