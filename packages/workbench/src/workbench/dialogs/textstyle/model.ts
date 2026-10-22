import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, type JsonObject, num, str } from "../common/json.ts";

/** A text style as the engine reports it (`style.list`). */
export interface TextStyleInfo {
  name: string;
  font: string;
  bigFont: string;
  height: number;
  widthFactor: number;
  /** Degrees. */
  oblique: number;
  backwards: boolean;
  upsideDown: boolean;
  vertical: boolean;
  annotative: boolean;
}

/** One row of the dialog: what the engine has (`original`, absent for a new style) and what is edited. */
export interface StyleDraft extends TextStyleInfo {
  key: string;
  original: TextStyleInfo | null;
  deleted: boolean;
}

export interface StyleList {
  current: string;
  styles: TextStyleInfo[];
}

/** The `style.list` answer; anything missing falls back to what a new style starts with. */
export function stylesFromEngine(answer: JsonValue): StyleList {
  const o = asObject(answer);
  const styles = asArray(o.styles).map((entry): TextStyleInfo => {
    const s = asObject(entry);
    return {
      name: str(s.name),
      font: str(s.font),
      bigFont: str(s.bigFont),
      height: num(s.height, 0),
      widthFactor: num(s.widthFactor, 1),
      oblique: num(s.oblique, 0),
      backwards: bool(s.backwards),
      upsideDown: bool(s.upsideDown),
      vertical: bool(s.vertical),
      annotative: bool(s.annotative),
    };
  });
  return { current: str(o.current, "Standard"), styles: styles.filter((s) => s.name !== "") };
}

export function draftsFromStyles(styles: readonly TextStyleInfo[]): StyleDraft[] {
  return styles.map((s) => ({ ...s, key: s.name, original: s, deleted: false }));
}

/** A new style starts like the one it is made from. */
export function newStyleDraft(key: string, name: string, basedOn: TextStyleInfo): StyleDraft {
  return { ...basedOn, name, key, original: null, deleted: false };
}

export function uniqueStyleName(drafts: readonly { name: string }[]): string {
  const taken = new Set(drafts.map((d) => d.name.toLowerCase()));
  for (let n = 1; ; n += 1) if (!taken.has(`style${n}`)) return `Style${n}`;
}

export interface StyleOperation {
  id: "style" | "style.rename" | "style.delete" | "style.current";
  params: JsonObject;
}

const FIELDS = [
  "font",
  "bigFont",
  "height",
  "widthFactor",
  "oblique",
  "backwards",
  "upsideDown",
  "vertical",
  "annotative",
] as const;

/**
 * The commands that bring the engine's styles to the edited ones: deletions, renames, edits and new
 * styles (the `style` command makes a style it does not know), then the current style. A style is
 * never made current by editing it (`current: false`): that is the dialog's own choice.
 */
export function styleOperations(
  drafts: readonly StyleDraft[],
  engineCurrent: string,
  wantedCurrentKey: string,
): StyleOperation[] {
  const ops: StyleOperation[] = [];
  const wanted = drafts.find((d) => d.key === wantedCurrentKey && !d.deleted);
  const currentChanged = wanted !== undefined && wanted.original?.name !== engineCurrent;
  // The style being replaced as current can only go once another one is current.
  if (currentChanged && wanted.original !== null) {
    ops.push({ id: "style.current", params: { name: wanted.original.name } });
  }
  for (const d of drafts) {
    if (d.deleted && d.original !== null) ops.push({ id: "style.delete", params: { name: d.original.name } });
  }
  for (const d of drafts) {
    if (d.deleted) continue;
    if (d.original !== null && d.original.name !== d.name) {
      ops.push({ id: "style.rename", params: { from: d.original.name, to: d.name } });
    }
    const params: JsonObject = { name: d.name, current: false };
    let edited = d.original === null;
    for (const field of FIELDS) {
      if (d.original === null || d.original[field] !== d[field]) {
        params[field] = d[field];
        edited = true;
      }
    }
    if (edited) ops.push({ id: "style", params });
  }
  if (currentChanged && wanted.original === null) {
    ops.push({ id: "style.current", params: { name: wanted.name } });
  }
  return ops;
}

/** The fonts the list offers: those the drawing's styles use (the engine has no font list to ask yet). */
export function fontChoices(styles: readonly TextStyleInfo[]): string[] {
  const seen = new Map<string, string>();
  for (const s of styles)
    if (s.font !== "" && !seen.has(s.font.toLowerCase())) seen.set(s.font.toLowerCase(), s.font);
  return [...seen.values()];
}
