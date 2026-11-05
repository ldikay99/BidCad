import type { ColorInfo, JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../../engine/index.ts";
import { num } from "../common/json.ts";
import { readVars } from "../common/vars.ts";
import { hexFromRgb } from "./colors.ts";

/**
 * The colour new objects get, from CECOLOR (an ACI number, 256 ByLayer, 0 ByBlock) and CECOLOR_RGB (a true
 * colour as 0xRRGGBB, black included; `null` while CECOLOR alone is the colour).
 */
export function currentColorFromVars(vars: Readonly<Record<string, JsonValue | undefined>>): ColorInfo {
  const rgb = vars.CECOLOR_RGB;
  if (typeof rgb === "number" && Number.isInteger(rgb) && rgb >= 0 && rgb <= 0xffffff) {
    return { kind: "rgb", value: hexFromRgb((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255) };
  }
  const aci = num(vars.CECOLOR, 256);
  if (aci === 0) return { kind: "byBlock" };
  if (aci >= 1 && aci <= 255) return { kind: "index", value: aci };
  return { kind: "byLayer" };
}

/**
 * The colour new objects get, read from the engine: CECOLOR and CECOLOR_RGB, which the engine always
 * answers (CECOLOR_RGB is `null` without a true colour), so neither read is ever refused.
 */
export async function readCurrentColor(session: EngineSession): Promise<ColorInfo> {
  return currentColorFromVars(await readVars(session, ["CECOLOR", "CECOLOR_RGB"]));
}
