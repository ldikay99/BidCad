import type { JsonValue } from "@bidcad/engine-client";
import { STANDARD_LINEWEIGHTS_MM } from "../../palettes/format.ts";

/** Lineweight codes as the engine reports them: hundredths of a millimetre, or -1 ByLayer, -2 ByBlock, -3 Default. */
export const BY_LAYER = -1;
export const BY_BLOCK = -2;
export const DEFAULT_WEIGHT = -3;

/** The codes a lineweight list offers, in order: the special values first, then the standard weights. */
export function lineweightCodes(options: { byLayer: boolean; byBlock: boolean }): number[] {
  const codes: number[] = [];
  if (options.byLayer) codes.push(BY_LAYER);
  if (options.byBlock) codes.push(BY_BLOCK);
  codes.push(DEFAULT_WEIGHT);
  for (const mm of STANDARD_LINEWEIGHTS_MM) codes.push(Math.round(mm * 100));
  return codes;
}

/** A lineweight code as a command parameter: a name for the special values, else millimetres. */
export function lineweightParam(code: number): JsonValue {
  if (code === BY_LAYER) return "ByLayer";
  if (code === BY_BLOCK) return "ByBlock";
  if (code < 0) return "Default";
  return code / 100;
}
