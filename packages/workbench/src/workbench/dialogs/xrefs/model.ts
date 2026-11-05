import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, type JsonObject, num, str } from "../common/json.ts";

export type XrefStatus =
  | "Loaded"
  | "Unloaded"
  | "Not Found"
  | "Unresolved"
  | "Unreferenced"
  | "Not loaded"
  | "Other";

/** One external reference as the engine's `xref` command lists it. */
export interface XrefRow {
  name: string;
  /** The path as saved in the drawing (relative to its folder, or absolute). */
  path: string;
  /** Where the engine found the file ("" when it did not). */
  foundAt: string;
  type: "Attach" | "Overlay";
  status: XrefStatus;
  references: number;
  objects: number;
}

const STATUSES: readonly XrefStatus[] = [
  "Loaded",
  "Unloaded",
  "Not Found",
  "Unresolved",
  "Unreferenced",
  "Not loaded",
];

export function xrefsFromEngine(answer: JsonValue): XrefRow[] {
  return asArray(asObject(answer).xrefs).flatMap((item) => {
    const o = asObject(item);
    const name = str(o.name);
    if (name === "") return [];
    const status = STATUSES.find((s) => s === o.status) ?? "Other";
    return [
      {
        name,
        path: str(o.path),
        foundAt: str(o.foundAt),
        type: o.type === "Overlay" ? "Overlay" : "Attach",
        status,
        references: num(o.references, 0),
        objects: num(o.objects, 0),
      },
    ];
  });
}

export type XrefAction = "reload" | "unload" | "detach" | "bind" | "bindInsert" | "path" | "type";

/** The `-xref` call for an action on one xref (`value`: the new path, or the new type for `type`). */
export function xrefCall(action: XrefAction, name: string, value = ""): { id: string; params: JsonObject } {
  const names = [name];
  switch (action) {
    case "bindInsert":
      return { id: "-xref", params: { option: "bind", names, insert: true } };
    case "path":
      return { id: "-xref", params: { option: "path", names, path: value } };
    case "type":
      return { id: "-xref", params: { option: "type", names, overlay: value === "Overlay" } };
    default:
      return { id: "-xref", params: { option: action, names } };
  }
}

/** The xref name a file gets: its name without folders and extension, with what a name cannot hold removed. */
export function xrefNameFor(fileName: string): string {
  const file = fileName.split(/[\\/]/).pop() ?? fileName;
  const stem = file.includes(".") ? file.slice(0, file.lastIndexOf(".")) : file;
  return stem
    .replace(/[<>/\\":;?*|,=`]/g, "_")
    .trim()
    .slice(0, 255);
}

/**
 * Where a chosen file is mounted in the engine's file system, so an xref can point at it. The path is absolute:
 * a relative path is resolved against the drawing's own file, which a new drawing does not have yet, so a
 * Reload of the reference would not find it.
 */
export function mountPath(fileName: string): string {
  const safe = fileName.replace(/[^\w.\- ]+/g, "_").slice(-128) || "reference.dxf";
  return `/xrefs/${safe}`;
}

export interface AttachValues {
  name: string;
  /** The path the engine is given. */
  path: string;
  overlay: boolean;
  at: readonly [number, number];
  scale: number;
  rotation: number;
}

export function attachParams(values: AttachValues): JsonObject {
  return {
    path: values.path,
    name: values.name,
    overlay: values.overlay,
    at: [values.at[0], values.at[1]],
    scale: values.scale,
    rotation: values.rotation,
  };
}

export function validAttach(values: AttachValues): boolean {
  return values.path.trim() !== "" && values.name.trim() !== "" && values.scale > 0;
}
