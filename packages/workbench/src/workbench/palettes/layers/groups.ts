import type { LayerInfo } from "@bidcad/engine-client";

/**
 * Groups of layers, read from their names alone. Names that follow the common layer standards start with
 * a discipline letter (`A-` architecture, `E-` electrical, …); any other names are grouped by a prefix
 * they share before `-`, `_`, `$` or `|`. Nothing here changes the drawing: a group is only a way of
 * looking at the layer table.
 */
export type StandardGroup =
  | "architecture"
  | "notes"
  | "structure"
  | "electrical"
  | "plumbing"
  | "mechanical"
  | "fire"
  | "telecom"
  | "interiors"
  | "site"
  | "general"
  | "model3d"
  | "other";

export type GroupKey = StandardGroup | `prefix:${string}`;

export interface LayerGroup {
  key: GroupKey;
  /** The prefix as the drawing writes it, for a group made from a shared prefix; else `null`. */
  prefix: string | null;
  members: LayerInfo[];
}

/** The order the standard groups are listed in; prefix groups follow by name, then "Other". */
const ORDER: readonly StandardGroup[] = [
  "architecture",
  "notes",
  "structure",
  "electrical",
  "plumbing",
  "mechanical",
  "fire",
  "telecom",
  "interiors",
  "site",
  "general",
  "model3d",
];

const DISCIPLINES: Readonly<Record<string, StandardGroup>> = {
  a: "architecture",
  s: "structure",
  e: "electrical",
  p: "plumbing",
  m: "mechanical",
  f: "fire",
  t: "telecom",
  i: "interiors",
  c: "site",
  l: "site",
  g: "general",
};

const SEPARATOR = /[-_$|]/;

/** The group a name belongs to by the standards alone; `null` when the standards do not say. */
export function standardGroupOf(name: string): StandardGroup | null {
  if (/^3d[-_$]/i.test(name)) return "model3d";
  if (/^a[-_$]anno([-_$]|$)/i.test(name)) return "notes";
  const letter = /^([a-z])[-_$]/i.exec(name)?.[1];
  return letter === undefined ? null : (DISCIPLINES[letter.toLowerCase()] ?? null);
}

/** The text before the first separator (`""` when the name starts with one or has none). */
function prefixOf(name: string): string {
  const at = name.search(SEPARATOR);
  return at > 0 ? name.slice(0, at) : "";
}

/** The layers (already sorted) in their groups, groups in display order; empty groups are left out. */
export function groupLayers(layers: readonly LayerInfo[]): LayerGroup[] {
  const shared = new Map<string, number>();
  for (const layer of layers) {
    if (standardGroupOf(layer.name) !== null) continue;
    const prefix = prefixOf(layer.name).toLowerCase();
    if (prefix !== "") shared.set(prefix, (shared.get(prefix) ?? 0) + 1);
  }
  const groups = new Map<GroupKey, LayerGroup>();
  for (const layer of layers) {
    let key: GroupKey | null = standardGroupOf(layer.name);
    let prefix: string | null = null;
    if (key === null) {
      const own = prefixOf(layer.name);
      if (own !== "" && (shared.get(own.toLowerCase()) ?? 0) > 1) {
        key = `prefix:${own.toLowerCase()}`;
        prefix = own;
      } else key = "other";
    }
    const group = groups.get(key);
    if (group === undefined) groups.set(key, { key, prefix, members: [layer] });
    else group.members.push(layer);
  }
  const rank = (group: LayerGroup): number => {
    if (group.key === "other") return ORDER.length + 1;
    const at = ORDER.indexOf(group.key as StandardGroup);
    return at < 0 ? ORDER.length : at;
  };
  return [...groups.values()].sort((a, b) => rank(a) - rank(b) || a.key.localeCompare(b.key));
}
