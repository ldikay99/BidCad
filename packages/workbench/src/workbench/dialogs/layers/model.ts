import type { ColorInfo, LayerInfo } from "@bidcad/engine-client";
import type { JsonObject } from "../common/json.ts";
import { colorParam, sameColor } from "../pickers/colors.ts";
import { lineweightParam } from "../pickers/lineweights.ts";

/**
 * One row of the Layer Properties Manager while it is open: what the engine reported (`original`, absent
 * for a layer made in the dialog) and what the person has edited since. Nothing reaches the engine until
 * OK or Apply, which turns the differences into commands (`operations`).
 */
export interface LayerDraft {
  /** Stable for the life of the dialog (the original name, or `new:<n>`). */
  key: string;
  original: LayerInfo | null;
  name: string;
  color: ColorInfo;
  linetype: string;
  /** The engine's lineweight code (hundredths of a millimetre, -3 Default). */
  lineweight: number;
  on: boolean;
  frozen: boolean;
  locked: boolean;
  plot: boolean;
  /** Percent, 0 to 90. */
  transparency: number;
  description: string;
  deleted: boolean;
}

/** The rows of the dialog for a layer table. */
export function draftsFromLayers(layers: readonly LayerInfo[]): LayerDraft[] {
  return layers.map((layer) => ({
    key: layer.name,
    original: layer,
    name: layer.name,
    color: layer.color,
    linetype: layer.linetype,
    lineweight: layer.lineweight,
    on: layer.on,
    frozen: layer.frozen,
    locked: layer.locked,
    plot: layer.plot,
    transparency: layer.transparency,
    description: layer.description,
    deleted: false,
  }));
}

/** A layer made in the dialog; it starts like the layer it is based on (or like layer 0 would). */
export function newDraft(key: string, name: string, basedOn?: LayerDraft): LayerDraft {
  return {
    key,
    original: null,
    name,
    color: basedOn?.color ?? { kind: "index", value: 7 },
    linetype: basedOn?.linetype ?? "Continuous",
    lineweight: basedOn?.lineweight ?? -3,
    on: true,
    frozen: false,
    locked: false,
    plot: true,
    transparency: basedOn?.transparency ?? 0,
    description: "",
    deleted: false,
  };
}

/** `Layer1`, `Layer2`, … the first name neither the engine's layers nor the new ones use (names ignore case). */
export function uniqueLayerName(drafts: readonly LayerDraft[]): string {
  const taken = new Set(drafts.map((d) => d.name.toLowerCase()));
  for (let n = 1; ; n += 1) {
    if (!taken.has(`layer${n}`)) return `Layer${n}`;
  }
}

/** Layers the engine never lets go. */
export function isProtected(draft: LayerDraft, wantedCurrentKey: string): boolean {
  const name = draft.original?.name;
  return draft.key === wantedCurrentKey || name === "0" || name?.toLowerCase() === "defpoints";
}

export interface LayerOperation {
  /** The command id. */
  id: "layer.new" | "layer.set" | "layer.delete" | "layer.current";
  params: JsonObject;
}

/** The properties of `draft` that differ from what the engine reported, as `layer.set` parameters. */
function changes(draft: LayerDraft, original: LayerInfo): JsonObject {
  const out: JsonObject = {};
  if (draft.on !== original.on) out.on = draft.on;
  if (draft.frozen !== original.frozen) out.frozen = draft.frozen;
  if (draft.locked !== original.locked) out.locked = draft.locked;
  if (draft.plot !== original.plot) out.plot = draft.plot;
  if (!sameColor(draft.color, original.color)) out.color = colorParam(draft.color);
  if (draft.linetype !== original.linetype) out.linetype = draft.linetype;
  if (draft.lineweight !== original.lineweight) out.lineweight = lineweightParam(draft.lineweight);
  if (draft.transparency !== original.transparency) out.transparency = draft.transparency;
  if (draft.description !== original.description) out.description = draft.description;
  if (draft.name !== original.name) out.newName = draft.name;
  return out;
}

/**
 * The commands that turn the engine's layer table into the edited one, in an order the engine accepts:
 * the new current layer first when it is an existing one (so the layer it replaces can go), then
 * deletions, then edits and renames, then new layers, then the current layer when it is a new one.
 * Applying stops at the first refusal; what was applied before it stays applied.
 */
export function operations(
  drafts: readonly LayerDraft[],
  engineCurrent: string,
  wantedCurrentKey: string,
): LayerOperation[] {
  const ops: LayerOperation[] = [];
  const wanted = drafts.find((d) => d.key === wantedCurrentKey && !d.deleted);
  const currentChanged = wanted !== undefined && wanted.original?.name !== engineCurrent;
  if (currentChanged && wanted.original !== null) {
    ops.push({ id: "layer.current", params: { name: wanted.original.name } });
  }
  for (const d of drafts) {
    if (d.deleted && d.original !== null) ops.push({ id: "layer.delete", params: { name: d.original.name } });
  }
  for (const d of drafts) {
    if (d.deleted || d.original === null) continue;
    const diff = changes(d, d.original);
    if (Object.keys(diff).length > 0)
      ops.push({ id: "layer.set", params: { name: d.original.name, ...diff } });
  }
  for (const d of drafts) {
    if (d.deleted || d.original !== null) continue;
    const params: JsonObject = {
      name: d.name,
      color: colorParam(d.color),
      linetype: d.linetype,
      lineweight: lineweightParam(d.lineweight),
      on: d.on,
      frozen: d.frozen,
      locked: d.locked,
      plot: d.plot,
      transparency: d.transparency,
      description: d.description,
    };
    ops.push({ id: "layer.new", params });
  }
  if (currentChanged && wanted.original === null) {
    ops.push({ id: "layer.current", params: { name: wanted.name } });
  }
  return ops;
}

/** Whether applying would do anything. */
export function hasChanges(
  drafts: readonly LayerDraft[],
  engineCurrent: string,
  wantedCurrentKey: string,
): boolean {
  return operations(drafts, engineCurrent, wantedCurrentKey).length > 0;
}

/** The layer rows a selection edit reaches: every selected row when the edited row is one of them, else only it. */
export function editTargets(selected: ReadonlySet<string>, editedKey: string): ReadonlySet<string> {
  return selected.has(editedKey) ? selected : new Set([editedKey]);
}
