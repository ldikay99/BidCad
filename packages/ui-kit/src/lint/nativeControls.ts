/*
 * Source scanner for the no-native-controls rule (R-40, docs/design/controls.md). It reads TSX/TS text and
 * reports native controls and native tooltips in it. Pure text in, violations out (no file access), so it
 * runs in any test environment; `scanDirectory.ts` adds the file walking.
 *
 * It is a scanner, not a parser: it blanks comments, finds intrinsic (lower-case) JSX tags, and looks at
 * their attributes at brace depth zero. That is enough to catch what this rule targets without a compiler.
 */

export type NativeRule =
  | "select"
  | "datalist"
  | "list-attribute"
  | "title-attribute"
  | "svg-title"
  | "input-type";

export interface NativeControlViolation {
  file: string;
  /** 1-based line of the offending tag or call. */
  line: number;
  rule: NativeRule;
  /** What to use instead. */
  fix: string;
  /** The offending text, trimmed. */
  excerpt: string;
}

/** Input types whose look the browser or OS owns. */
export const NATIVE_INPUT_TYPES = [
  "color",
  "date",
  "time",
  "datetime-local",
  "month",
  "week",
  "number",
  "range",
  "checkbox",
  "radio",
] as const;

const FIXES: Record<NativeRule, string> = {
  select: "use Select (fixed list) or Combobox (free text with suggestions) from @bidcad/ui-kit",
  datalist: "use Combobox from @bidcad/ui-kit",
  "list-attribute": "use Combobox from @bidcad/ui-kit",
  "title-attribute": "use Tooltip / WithTooltip from @bidcad/ui-kit, and aria-label for the accessible name",
  "svg-title": "give the Icon an aria-label (Icon title prop) and use Tooltip for hover text",
  "input-type":
    "use ColorSwatchButton (colour), Checkbox, Radio, Toggle, Input with inputMode (numbers) or the own control",
};

/** Replaces comments with spaces (newlines kept) so line numbers survive and prose is never scanned. */
export function blankComments(source: string): string {
  let out = "";
  let i = 0;
  let quote: string | null = null;
  while (i < source.length) {
    const c = source[i] ?? "";
    const next = source[i + 1] ?? "";
    if (quote !== null) {
      out += c;
      if (c === "\\") {
        out += next;
        i += 2;
        continue;
      }
      if (c === quote) quote = null;
      i += 1;
      continue;
    }
    if (c === '"' || c === "'" || c === "`") {
      quote = c;
      out += c;
      i += 1;
    } else if (c === "/" && next === "/") {
      while (i < source.length && source[i] !== "\n") {
        out += " ";
        i += 1;
      }
    } else if (c === "/" && next === "*") {
      const end = source.indexOf("*/", i + 2);
      const stop = end === -1 ? source.length : end + 2;
      for (; i < stop; i += 1) out += source[i] === "\n" ? "\n" : " ";
    } else {
      out += c;
      i += 1;
    }
  }
  return out;
}

interface Tag {
  name: string;
  start: number;
  /** The whole opening tag text. */
  full: string;
  /** The same text with everything inside braces and quotes removed: the attributes at depth zero. */
  shallow: string;
}

const IDENT = /[A-Za-z0-9_$]/;

/** Reads the opening tag that starts at `from` (the `<`); `null` when it does not look like JSX. */
function readTag(text: string, from: number, name: string): Tag | null {
  let depth = 0;
  let quote: string | null = null;
  let shallow = "";
  let i = from + 1 + name.length;
  for (; i < text.length; i += 1) {
    const c = text[i] ?? "";
    if (quote !== null) {
      if (c === "\\") {
        i += 1;
      } else if (c === quote) {
        quote = null;
      }
      continue;
    }
    if (c === '"' || c === "'" || c === "`") {
      quote = c;
      if (depth === 0) shallow += '""';
      continue;
    }
    if (c === "{") {
      depth += 1;
      if (depth === 1) shallow += "{}";
      continue;
    }
    if (c === "}") {
      depth -= 1;
      if (depth < 0) return null;
      continue;
    }
    if (depth === 0) {
      if (c === ">") return { name, start: from, full: text.slice(from, i + 1), shallow };
      if (c === ";" || c === "(" || c === ")") return null;
      shallow += c;
    }
  }
  return null;
}

function lineOf(text: string, index: number): number {
  let line = 1;
  for (let i = 0; i < index; i += 1) if (text[i] === "\n") line += 1;
  return line;
}

function excerpt(tag: Tag): string {
  return tag.full.replace(/\s+/g, " ").slice(0, 120);
}

/** Reports the native controls and native tooltips in one source file's text. */
export function scanSourceForNativeControls(source: string, file = "<source>"): NativeControlViolation[] {
  const text = blankComments(source);
  const found: NativeControlViolation[] = [];
  const add = (rule: NativeRule, index: number, shown: string) =>
    found.push({ file, line: lineOf(text, index), rule, fix: FIXES[rule], excerpt: shown });

  for (const match of text.matchAll(/<([a-z][a-z0-9-]*)/g)) {
    const at = match.index;
    const name = match[1] ?? "";
    const before = at === 0 ? "" : (text[at - 1] ?? "");
    // `Array<string>` and `a<b` are not tags: a JSX tag does not follow an identifier character.
    if (before !== "" && IDENT.test(before)) continue;
    const tag = readTag(text, at, name);
    if (tag === null) continue;
    if (name === "select") add("select", at, excerpt(tag));
    if (name === "datalist") add("datalist", at, excerpt(tag));
    if (name === "title") add("svg-title", at, excerpt(tag));
    if (/(^|\s)title\s*=/.test(tag.shallow)) add("title-attribute", at, excerpt(tag));
    if (name === "input") {
      if (/(^|\s)list\s*=/.test(tag.shallow)) add("list-attribute", at, excerpt(tag));
      const kind = /(^|\s)type\s*=\s*\{?\s*(["'])([a-z-]+)\2/.exec(tag.full);
      const type = kind?.[3];
      if (type !== undefined && (NATIVE_INPUT_TYPES as readonly string[]).includes(type)) {
        add("input-type", at, excerpt(tag));
      }
    }
  }

  for (const match of text.matchAll(/\.setAttribute\(\s*["']title["']/g)) {
    add("title-attribute", match.index, match[0]);
  }
  for (const match of text.matchAll(/createElement\(\s*["'](select|datalist)["']/g)) {
    add(match[1] === "select" ? "select" : "datalist", match.index, match[0]);
  }
  return found.sort((a, b) => a.line - b.line);
}

/** One line per violation, for assertion messages. */
export function formatViolations(violations: readonly NativeControlViolation[]): string {
  return violations.map((v) => `${v.file}:${v.line} [${v.rule}] ${v.excerpt}\n    -> ${v.fix}`).join("\n");
}
