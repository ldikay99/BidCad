import type { LayerInfo } from "@bidcad/engine-client";
import type { JsonObject } from "../../dialogs/common/json.ts";

/**
 * What the palette asks the engine for when many layers change at once: the `set` entries of one
 * `layer.apply` call (one undo step, all or nothing). Only the layers that differ are listed.
 */
export type LayerField = "on" | "frozen" | "locked" | "plot";

export const LAYER_FIELDS: readonly LayerField[] = ["on", "frozen", "locked", "plot"];

/** `true` or `false` when every layer agrees, else `"mixed"`. */
export type SwitchState = boolean | "mixed";

export function stateOf(members: readonly LayerInfo[], value: (layer: LayerInfo) => boolean): SwitchState {
  let yes = false;
  let no = false;
  for (const layer of members) {
    if (value(layer)) yes = true;
    else no = true;
    if (yes && no) return "mixed";
  }
  return yes;
}

export interface SetPlan {
  set: JsonObject[];
  /** The current layer was left thawed: the engine never freezes it. */
  keptCurrent: boolean;
}

/** One property for many layers. */
export function fieldPlan(
  layers: readonly LayerInfo[],
  field: LayerField,
  value: boolean,
  current: string,
): SetPlan {
  const set: JsonObject[] = [];
  let keptCurrent = false;
  for (const layer of layers) {
    if (layer[field] === value) continue;
    if (field === "frozen" && value && layer.name === current) keptCurrent = true;
    else set.push({ name: layer.name, [field]: value });
  }
  return { set, keptCurrent };
}

/** Whether objects on the layer are drawn. */
export function visible(layer: LayerInfo): boolean {
  return layer.on && !layer.frozen;
}

/** The entry that makes `layer` visible or hidden; `null` when it already is. */
function visibility(layer: LayerInfo, show: boolean): JsonObject | null {
  if (!show) return visible(layer) ? { name: layer.name, on: false } : null;
  if (visible(layer)) return null;
  const entry: JsonObject = { name: layer.name };
  if (!layer.on) entry.on = true;
  if (layer.frozen) entry.frozen = false;
  return entry;
}

/** Show (`true`), hide (`false`) or leave alone (`null`) each layer. */
export function visibilityPlan(
  layers: readonly LayerInfo[],
  wanted: (layer: LayerInfo) => boolean | null,
): JsonObject[] {
  const set: JsonObject[] = [];
  for (const layer of layers) {
    const show = wanted(layer);
    if (show === null) continue;
    const entry = visibility(layer, show);
    if (entry !== null) set.push(entry);
  }
  return set;
}

/** Every hidden layer shown, every shown one hidden. */
export function invertPlan(layers: readonly LayerInfo[]): JsonObject[] {
  return visibilityPlan(layers, (layer) => !visible(layer));
}

/**
 * "Only these": the kept layers shown, all others off. When the current layer is not kept the first kept
 * one becomes current, so new objects do not land on a hidden layer (as `layiso` does).
 */
export function isolatePlan(
  layers: readonly LayerInfo[],
  keep: ReadonlySet<string>,
  current: string,
): JsonObject {
  const set = visibilityPlan(layers, (layer) => keep.has(layer.name));
  const params: JsonObject = {};
  if (set.length > 0) params.set = set;
  const first = layers.find((layer) => keep.has(layer.name));
  if (first !== undefined && !keep.has(current)) params.current = first.name;
  return params;
}
