import type { JsonValue, LinetypeInfo } from "@bidcad/engine-client";
import { num } from "../common/json.ts";

/** What the Linetype Manager edits besides loading (which is its own dialog). */
export interface LinetypeValues {
  /** The linetype new objects get (CELTYPE). */
  current: string;
  /** LTSCALE: the global scale factor. */
  globalScale: number;
  /** CELTSCALE: the current object scale. */
  objectScale: number;
  /** Names to delete, for unused linetypes. */
  deleted: readonly string[];
}

export interface LinetypeOperation {
  id: "purge" | "linetype" | "ltscale" | "setvar";
  params: JsonValue;
}

/** Linetypes that are always there. */
export function isBuiltIn(name: string): boolean {
  const key = name.toLowerCase();
  return key === "bylayer" || key === "byblock" || key === "continuous";
}

/** The commands that turn what the engine reported into what the dialog shows: purge, current, scales. */
export function linetypeOperations(initial: LinetypeValues, values: LinetypeValues): LinetypeOperation[] {
  const ops: LinetypeOperation[] = [];
  if (values.deleted.length > 0) {
    ops.push({ id: "purge", params: { type: "linetypes", names: values.deleted.join(",") } });
  }
  if (values.current !== initial.current) ops.push({ id: "linetype", params: { current: values.current } });
  if (values.globalScale !== initial.globalScale)
    ops.push({ id: "ltscale", params: { scale: values.globalScale } });
  if (values.objectScale !== initial.objectScale) {
    ops.push({ id: "setvar", params: { name: "CELTSCALE", value: values.objectScale } });
  }
  return ops;
}

export function scalesFromVars(vars: Readonly<Record<string, JsonValue | undefined>>): {
  globalScale: number;
  objectScale: number;
} {
  const positive = (v: JsonValue | undefined) => {
    const n = num(v, 1);
    return n > 0 ? n : 1;
  };
  return { globalScale: positive(vars.LTSCALE), objectScale: positive(vars.CELTSCALE) };
}

/** Linetypes still shown: the loaded ones that were not marked for deletion. */
export function visibleLinetypes(all: readonly LinetypeInfo[], deleted: readonly string[]): LinetypeInfo[] {
  const gone = new Set(deleted.map((n) => n.toLowerCase()));
  return all.filter((l) => !gone.has(l.name.toLowerCase()));
}
