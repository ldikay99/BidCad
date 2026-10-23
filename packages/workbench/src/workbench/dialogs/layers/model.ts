import type { ColorInfo, LayerInfo } from "@bidcad/engine-client";
import type { JsonObject } from "../common/json.ts";
import { colorParam, sameColor } from "../pickers/colors.ts";
import { lineweightParam } from "../pickers/lineweights.ts";

/**
 * One row of the Layer Properties Manager while it is open: what the engine reported (`original`, absent
 * for a layer made in the dialog) and what the person has edited since. Nothing reaches the engine until
 * OK or Apply, which turns the differences into one `layer.apply` call (`applyPlan`).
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

/**
 * Layers the engine never lets go: layer 0, Defpoints, the layer that will be current and the layer that
 * is current now (`layer.apply` deletes before it changes the current layer, so the layer that is current
 * in the drawing can only go once another one has been made current and applied).
 */
export function isProtected(draft: LayerDraft, wantedCurrentKey: string, engineCurrent = ""): boolean {
  const name = draft.original?.name;
  return (
    draft.key === wantedCurrentKey ||
    name === "0" ||
    name?.toLowerCase() === "defpoints" ||
    (name !== undefined && name.toLowerCase() === engineCurrent.toLowerCase())
  );
}

/** The colour of a draft as the engine resolved it, while the colour is still the one it reported. */
export function draftRgb(draft: LayerDraft): string | undefined {
  const original = draft.original;
  if (original === null || !sameColor(draft.color, original.color)) return undefined;
  return original.rgb;
}

/** The lists of one `layer.apply` call. */
export type ApplyList = "create" | "set" | "delete" | "current";

/**
 * One `layer.apply` call for everything the person changed, with the row behind each entry so that a
 * refusal naming `set[2]` can be shown on its row.
 */
export interface LayerApplyPlan {
  /** The call's parameters: `{ create?, set?, delete?, current? }` (empty lists are left out). */
  params: JsonObject;
  /** The draft key of each entry, by list (`current` has at most one). */
  keys: Readonly<Record<ApplyList, readonly string[]>>;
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
 * Everything the person changed as the parameters of ONE `layer.apply` call (one undo step, all or
 * nothing): new layers (`create`), edited and renamed ones (`set`, by their original names), deleted ones
 * (`delete`) and the layer that becomes current (`current`, by its name after the renames). The engine
 * applies them in that order, each against the drawing the earlier ones left. `null` when nothing changed.
 */
export function applyPlan(
  drafts: readonly LayerDraft[],
  engineCurrent: string,
  wantedCurrentKey: string,
): LayerApplyPlan | null {
  const create: JsonObject[] = [];
  const set: JsonObject[] = [];
  const remove: string[] = [];
  const keys: Record<ApplyList, string[]> = { create: [], set: [], delete: [], current: [] };
  for (const d of drafts) {
    if (d.deleted) {
      // A layer made and deleted inside the dialog never reaches the engine.
      if (d.original !== null) {
        remove.push(d.original.name);
        keys.delete.push(d.key);
      }
    } else if (d.original === null) {
      create.push({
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
      });
      keys.create.push(d.key);
    } else {
      const diff = changes(d, d.original);
      if (Object.keys(diff).length > 0) {
        set.push({ name: d.original.name, ...diff });
        keys.set.push(d.key);
      }
    }
  }
  const wanted = drafts.find((d) => d.key === wantedCurrentKey && !d.deleted);
  const currentChanged = wanted !== undefined && wanted.original?.name !== engineCurrent;
  const params: JsonObject = {};
  if (create.length > 0) params.create = create;
  if (set.length > 0) params.set = set;
  if (remove.length > 0) params.delete = remove;
  if (currentChanged) {
    params.current = wanted.name;
    keys.current.push(wanted.key);
  }
  return Object.keys(params).length === 0 ? null : { params, keys };
}

/** Whether applying would do anything. */
export function hasChanges(
  drafts: readonly LayerDraft[],
  engineCurrent: string,
  wantedCurrentKey: string,
): boolean {
  return applyPlan(drafts, engineCurrent, wantedCurrentKey) !== null;
}

/** The refusal of one entry of a `layer.apply` call, as the engine words it (`set[1]: no layer \`X\``). */
export interface ApplyRefusal {
  list: ApplyList;
  index: number;
  /** The engine's message for that entry, without the list prefix. */
  message: string;
}

const ENTRY_REFUSAL = /(create|set|delete|current)\[(\d+)\]: (.*)$/s;

/** Reads which entry the engine refused; `null` when the message names none (a refusal of the whole call). */
export function parseApplyRefusal(message: string): ApplyRefusal | null {
  const m = ENTRY_REFUSAL.exec(message);
  if (m === null) return null;
  return { list: m[1] as ApplyList, index: Number(m[2]), message: (m[3] ?? "").trim() };
}

/** The row an engine refusal belongs to, with the engine's words for it; `null` for a whole-call refusal. */
export function refusedRow(plan: LayerApplyPlan, message: string): { key: string; message: string } | null {
  const refusal = parseApplyRefusal(message);
  if (refusal === null) return null;
  const key = plan.keys[refusal.list][refusal.index];
  return key === undefined ? null : { key, message: refusal.message };
}

/** The layer rows a selection edit reaches: every selected row when the edited row is one of them, else only it. */
export function editTargets(selected: ReadonlySet<string>, editedKey: string): ReadonlySet<string> {
  return selected.has(editedKey) ? selected : new Set([editedKey]);
}
