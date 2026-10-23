import type { JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, type JsonObject, num, str } from "../common/json.ts";

/** One object that holds the text searched for. */
export interface FindMatch {
  handle: string;
  /** The object's type ("Text", "MText", "Insert", "Table", …). */
  type: string;
  /** How many times the text occurs in it. */
  count: number;
}

export interface FindResult {
  matches: FindMatch[];
  total: number;
}

export function resultFromEngine(answer: JsonValue): FindResult {
  const o = asObject(answer);
  return {
    matches: asArray(o.matches)
      .map((raw): FindMatch => {
        const m = asObject(raw);
        return { handle: str(m.handle), type: str(m.type), count: num(m.count, 1) };
      })
      .filter((m) => m.handle !== ""),
    total: num(o.total, 0),
  };
}

export interface FindOptions {
  matchCase: boolean;
  wholeWord: boolean;
}

/** The JSON form of FIND: with `replace` it replaces in every object, without it it selects the matches. */
export function findParams(find: string, replace: string | null, options: FindOptions): JsonObject {
  const params: JsonObject = { find, matchCase: options.matchCase, wholeWord: options.wholeWord };
  if (replace !== null) params.replace = replace;
  return params;
}

const WORD = /[\p{L}\p{N}]/u;

function isWordChar(char: string | undefined): boolean {
  return char !== undefined && WORD.test(char);
}

/**
 * Replaces the occurrences of `find` in `text` as FIND does (case folding unless `matchCase`; with
 * `wholeWord` an occurrence counts only between characters that are not letters or digits). Returns
 * the new text and how many occurrences changed.
 */
export function replaceText(
  text: string,
  find: string,
  replacement: string,
  options: FindOptions,
): { text: string; count: number } {
  if (find === "") return { text, count: 0 };
  const hay = options.matchCase ? text : text.toLowerCase();
  const needle = options.matchCase ? find : find.toLowerCase();
  // Case folding can change the length of a text; searching a differently sized copy would misplace
  // the replacements, so such a text is left to the engine.
  if (hay.length !== text.length) return { text, count: 0 };
  let out = "";
  let count = 0;
  let last = 0;
  let from = 0;
  for (;;) {
    const at = hay.indexOf(needle, from);
    if (at < 0) break;
    const end = at + needle.length;
    if (!options.wholeWord || (!isWordChar(hay[at - 1]) && !isWordChar(hay[end]))) {
      out += text.slice(last, at) + replacement;
      last = end;
      count += 1;
    }
    from = Math.max(end, at + 1);
    if (from >= hay.length) break;
  }
  return { text: out + text.slice(last), count };
}

/** What a `properties` answer says about the text of one object. */
export type ReplaceTarget =
  | { kind: "text"; value: string }
  | { kind: "mtext"; value: string }
  | { kind: "attributes"; values: { tag: string; value: string }[] }
  | { kind: "other" };

export function targetFromProperties(answer: JsonValue): ReplaceTarget {
  const o = asObject(asArray(asObject(answer).objects)[0]);
  const g = asObject(o.geometry);
  if (g.type === "insert") {
    return {
      kind: "attributes",
      values: asArray(g.attribs).map((raw) => {
        const a = asObject(raw);
        return { tag: str(a.tag), value: str(asObject(a.text).value) };
      }),
    };
  }
  switch (o.type) {
    case "Text":
      return { kind: "text", value: str(g.value) };
    case "MText":
      return { kind: "mtext", value: str(g.contents) };
    default:
      return { kind: "other" };
  }
}

/**
 * The command that makes `target` read as it would after replacing `find` with `replacement`: the JSON
 * of `properties.set` for text, or `attedit` for the attributes of a block reference. `null` when the
 * object holds no occurrence or is of a kind this cannot edit (Replace All handles those).
 */
export function replaceCall(
  handle: string,
  target: ReplaceTarget,
  find: string,
  replacement: string,
  options: FindOptions,
): { id: "properties.set" | "attedit"; params: JsonObject } | null {
  if (target.kind === "text" || target.kind === "mtext") {
    const r = replaceText(target.value, find, replacement, options);
    if (r.count === 0) return null;
    // MTEXT keeps its line breaks as `\P`; the property takes them as new lines.
    const text = target.kind === "mtext" ? r.text.replaceAll("\\P", "\n") : r.text;
    return { id: "properties.set", params: { handles: [handle], text } };
  }
  if (target.kind === "attributes") {
    const values: JsonObject = {};
    for (const a of target.values) {
      const r = replaceText(a.value, find, replacement, options);
      if (r.count > 0) values[a.tag] = r.text;
    }
    return Object.keys(values).length === 0 ? null : { id: "attedit", params: { handle, values } };
  }
  return null;
}
