import type { ColorInfo, JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../../engine/index.ts";
import { num } from "../common/json.ts";
import { readVar, readVars } from "../common/vars.ts";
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

/**
 * The colour new objects get, read from the engine. CECOLOR is always there. The engine keeps a true colour
 * in CECOLOR_RGB beside the nearest index colour in CECOLOR, and only while one is set, so it is asked for
 * only when CECOLOR holds an index colour: ByLayer and ByBlock (the usual cases) never ask for a variable
 * the engine may not have.
 */
export async function readCurrentColor(session: EngineSession): Promise<ColorInfo> {
  const vars = await readVars(session, ["CECOLOR"]);
  const aci = num(vars.CECOLOR, 256);
  if (aci >= 1 && aci <= 255) vars.CECOLOR_RGB = await readVar(session, "CECOLOR_RGB");
  return currentColorFromVars(vars);
}
