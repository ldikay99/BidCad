import type { LayerInfo } from "@bidcad/engine-client";
import type { GroupKey, LayerGroup } from "./groups.ts";

/** One line of the list: a group header or a layer. */
export type PanelRow =
  | {
      kind: "group";
      id: string;
      group: GroupKey;
      prefix: string | null;
      /** The layers the row stands for: all of them, or those a search found. */
      members: readonly LayerInfo[];
      total: number;
      open: boolean;
      pos: number;
      size: number;
    }
  | {
      kind: "layer";
      id: string;
      layer: LayerInfo;
      /** The group above it; `null` in a plain list. */
      group: GroupKey | null;
      pos: number;
      size: number;
    };

export interface RowsInput {
  /** Sorted by name. */
  layers: readonly LayerInfo[];
  groups: readonly LayerGroup[];
  grouped: boolean;
  query: string;
  /** The translated name of a group (searched like the layer names). */
  labelOf: (key: GroupKey, prefix: string | null) => string;
  isOpen: (key: GroupKey) => boolean;
}

export interface Rows {
  rows: PanelRow[];
  /** The layers the search found (all of them without a search). */
  found: readonly LayerInfo[];
  /** Whether group headers are shown (a drawing whose names make no groups stays a plain list). */
  tree: boolean;
}

/** The words typed in the search box; each must appear in the layer name or the group name. */
export function searchTerms(query: string): string[] {
  return query.toLowerCase().split(/\s+/).filter(Boolean);
}

function matches(terms: readonly string[], layer: LayerInfo, label: string): boolean {
  if (terms.length === 0) return true;
  const text = `${layer.name}\n${label}`.toLowerCase();
  return terms.every((term) => text.includes(term));
}

export function buildRows({ layers, groups, grouped, query, labelOf, isOpen }: RowsInput): Rows {
  const terms = searchTerms(query);
  const real = groups.length > 1 || (groups.length === 1 && groups[0]?.key !== "other");
  const tree = grouped && real;
  const labels = new Map<string, string>();
  if (terms.length > 0) {
    for (const group of groups) {
      const label = labelOf(group.key, group.prefix);
      for (const layer of group.members) labels.set(layer.name, label);
    }
  }
  const match = (layer: LayerInfo) => matches(terms, layer, labels.get(layer.name) ?? "");
  const found = terms.length === 0 ? layers : layers.filter(match);
  if (!tree) {
    const rows = found.map(
      (layer, index): PanelRow => ({
        kind: "layer",
        id: `l:${layer.name}`,
        layer,
        group: null,
        pos: index + 1,
        size: found.length,
      }),
    );
    return { rows, found, tree };
  }
  const shown = groups
    .map((group) => ({ group, members: terms.length === 0 ? group.members : group.members.filter(match) }))
    .filter((entry) => entry.members.length > 0);
  const rows: PanelRow[] = [];
  shown.forEach(({ group, members }, at) => {
    // A search shows what it finds, whatever was collapsed before.
    const open = terms.length > 0 || isOpen(group.key);
    rows.push({
      kind: "group",
      id: `g:${group.key}`,
      group: group.key,
      prefix: group.prefix,
      members,
      total: group.members.length,
      open,
      pos: at + 1,
      size: shown.length,
    });
    if (!open) return;
    members.forEach((layer, index) => {
      rows.push({
        kind: "layer",
        id: `l:${layer.name}`,
        layer,
        group: group.key,
        pos: index + 1,
        size: members.length,
      });
    });
  });
  return { rows, found, tree };
}

/**
 * The layers of the rows from `from` to `to` (either order): each layer row, and every layer of a
 * collapsed group row (or of the row the gesture started on).
 */
export function layersInRange(
  rows: readonly PanelRow[],
  from: number,
  to: number,
  origin: number = from,
): LayerInfo[] {
  const out = new Map<string, LayerInfo>();
  for (let index = Math.min(from, to); index <= Math.max(from, to); index += 1) {
    const row = rows[index];
    if (row === undefined) continue;
    if (row.kind === "layer") out.set(row.layer.name, row.layer);
    else if (!row.open || index === origin) for (const layer of row.members) out.set(layer.name, layer);
  }
  return [...out.values()];
}
