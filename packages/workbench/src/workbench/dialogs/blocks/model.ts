import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, type JsonObject, num, str } from "../common/json.ts";

/** A block of the drawing as `blocks.list` reports it. */
export interface BlockEntry {
  name: string;
  /** Objects in its definition. */
  entities: number;
  description: string;
  dynamic: boolean;
  /** An image of the block (PNG or SVG data URL) when the engine renders one; `null`: show a generic icon. */
  preview: string | null;
}

/** Longest image the list accepts (a data URL of this many characters). */
const MAX_PREVIEW = 200_000;

/** The `preview` of a listed block when it is an image data URL of a kind that cannot run anything. */
export function previewFrom(value: JsonValue | undefined): string | null {
  if (typeof value !== "string" || value.length > MAX_PREVIEW) return null;
  return /^data:image\/(png|svg\+xml|webp);base64,[A-Za-z0-9+/=]+$/.test(value) ? value : null;
}

/** The blocks of a `blocks.list` answer (those without a name are skipped). */
export function blocksFromEngine(answer: JsonValue): BlockEntry[] {
  return asArray(asObject(answer).blocks)
    .map((raw): BlockEntry => {
      const b = asObject(raw);
      return {
        name: str(b.name),
        entities: num(b.entities, 0),
        description: str(b.description),
        dynamic: bool(b.dynamic),
        preview: previewFrom(b.preview),
      };
    })
    .filter((b) => b.name !== "");
}

/** Blocks whose name contains the filter text (any case); an empty filter keeps them all. */
export function filterBlocks(blocks: readonly BlockEntry[], filter: string): BlockEntry[] {
  const needle = filter.trim().toLowerCase();
  return needle === "" ? [...blocks] : blocks.filter((b) => b.name.toLowerCase().includes(needle));
}

/** What the Insert dialog edits. */
export interface InsertSettings {
  name: string;
  point: readonly [number, number];
  /** OK asks for the insertion point on the drawing instead of using `point`. */
  onScreen: boolean;
  /** One factor for both axes; the Y field follows X. */
  uniform: boolean;
  scaleX: number;
  scaleY: number;
  /** Degrees. */
  rotation: number;
  explode: boolean;
}

export const DEFAULT_INSERT: InsertSettings = {
  name: "",
  point: [0, 0],
  onScreen: false,
  uniform: true,
  scaleX: 1,
  scaleY: 1,
  rotation: 0,
  explode: false,
};

/** The scale as the command takes it: one factor, or `[x, y]` when the axes differ. */
export function scaleParam(s: Pick<InsertSettings, "uniform" | "scaleX" | "scaleY">): JsonValue {
  return s.uniform || s.scaleX === s.scaleY ? s.scaleX : [s.scaleX, s.scaleY];
}

/** The JSON form of INSERT for the dialog's values at `at` (a point the dialog took or was given). */
export function insertParams(s: InsertSettings, at: readonly [number, number]): JsonObject {
  return {
    name: s.name,
    at: [at[0], at[1]],
    scale: scaleParam(s),
    rotation: s.rotation,
    explode: s.explode,
  };
}

/** Whether the scale fields hold usable values (the engine refuses a factor of zero). */
export function scaleValid(s: Pick<InsertSettings, "scaleX" | "scaleY" | "uniform">): boolean {
  return s.scaleX !== 0 && (s.uniform || s.scaleY !== 0);
}

/** One attribute definition of a block (`battman`). */
export interface AttributeDef {
  tag: string;
  prompt: string;
  default: string;
  invisible: boolean;
  constant: boolean;
  height: number;
  layer: string;
}

export interface AttributeListing {
  block: string;
  attributes: AttributeDef[];
  references: number;
}

export function listingFromEngine(answer: JsonValue): AttributeListing {
  const o = asObject(answer);
  return {
    block: str(o.block),
    attributes: asArray(o.attributes).map((raw): AttributeDef => {
      const a = asObject(raw);
      return {
        tag: str(a.tag),
        prompt: str(a.prompt),
        default: str(a.default),
        invisible: bool(a.invisible),
        constant: bool(a.constant),
        height: num(a.height, 0),
        layer: str(a.layer, "0"),
      };
    }),
    references: num(o.references, 0),
  };
}

/**
 * A definition in the manager. It keeps the tag it had in the engine (`origin`) while it is edited, so
 * renaming it is a rename and not a removal plus a new definition.
 */
export interface AttributeRow extends AttributeDef {
  origin: string;
}

/** The rows the manager starts from. */
export function rowsFromListing(listing: AttributeListing): AttributeRow[] {
  return listing.attributes.map((a) => ({ ...a, origin: a.tag }));
}

const EDITABLE = ["prompt", "default", "invisible", "constant", "height", "layer"] as const;

/**
 * The `battman` calls that bring the definitions of block `name` from `before` to `rows`: a removal per
 * missing definition, an edit per changed one (a renamed tag goes as `newTag`) and a final `order` when
 * the sequence differs. `sync` says whether the existing references follow each call.
 */
export function attributeOperations(
  name: string,
  before: readonly AttributeDef[],
  rows: readonly AttributeRow[],
  sync: boolean,
): JsonObject[] {
  const ops: JsonObject[] = [];
  const present = new Set(rows.map((r) => r.origin));
  for (const b of before) {
    if (!present.has(b.tag)) ops.push({ name, action: "remove", tag: b.tag, sync });
  }
  for (const row of rows) {
    const original = before.find((b) => b.tag === row.origin);
    if (original === undefined) continue;
    const change: JsonObject = {};
    if (row.tag !== original.tag) change.newTag = row.tag;
    for (const field of EDITABLE) if (row[field] !== original[field]) change[field] = row[field];
    if (Object.keys(change).length > 0)
      ops.push({ name, action: "edit", tag: original.tag, ...change, sync });
  }
  const kept = before.filter((b) => present.has(b.tag)).map((b) => b.tag);
  if (rows.length > 1 && rows.some((r, i) => r.origin !== kept[i])) {
    ops.push({ name, action: "order", order: rows.map((r) => r.tag), sync });
  }
  return ops;
}

/** One attribute of a block reference, as `properties` describes it. */
export interface ReferenceAttribute {
  tag: string;
  value: string;
  invisible: boolean;
  constant: boolean;
  height: number;
  rotation: number;
  widthFactor: number;
  oblique: number;
  style: string;
  /** The attribute's own layer, or `""` when it follows its definition. */
  layer: string;
}

export interface ReferenceInfo {
  handle: string;
  block: string;
  attributes: ReferenceAttribute[];
}

/** The first block reference in a `properties` answer that has attributes (`null` when there is none). */
export function referenceFromProperties(answer: JsonValue): ReferenceInfo | null {
  for (const raw of asArray(asObject(answer).objects)) {
    const o = asObject(raw);
    const g = asObject(o.geometry);
    // The engine names a block reference "Block Reference"; its geometry says what it is.
    if (g.type !== "insert" || typeof o.handle !== "string") continue;
    const attributes = asArray(g.attribs).map((r): ReferenceAttribute => {
      const a = asObject(r);
      const text = asObject(a.text);
      return {
        tag: str(a.tag),
        value: str(text.value),
        invisible: bool(a.invisible),
        constant: bool(a.constant),
        height: num(text.height, 0),
        rotation: (num(text.rotation, 0) * 180) / Math.PI,
        widthFactor: num(text.widthFactor, 1),
        oblique: num(text.oblique, 0),
        style: str(text.style, "Standard"),
        layer: str(asObject(a.props).layer),
      };
    });
    if (attributes.length > 0) return { handle: o.handle, block: str(g.block), attributes };
  }
  return null;
}

/** The `attedit` call for the values that changed (`null` when none did). Constant attributes are not editable. */
export function attributeValues(
  handle: string,
  before: readonly ReferenceAttribute[],
  after: readonly ReferenceAttribute[],
): JsonObject | null {
  const values: JsonObject = {};
  for (const a of after) {
    const original = before.find((b) => b.tag === a.tag);
    if (original !== undefined && !a.constant && original.value !== a.value) values[a.tag] = a.value;
  }
  return Object.keys(values).length === 0 ? null : { handle, values };
}
