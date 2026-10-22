import type { CommandInfo } from "@bidcad/engine-client";

/** Most suggestions shown at once. */
export const SUGGESTION_LIMIT = 12;

export interface Suggestion {
  /** What completing inserts: the command id, with the transparent `'` prefix when typed. */
  text: string;
  command: CommandInfo;
  /** The alias the query matched, when it was an alias. */
  alias: string | null;
}

/** Whether to suggest commands for what is typed: a word at `Command:` (or `'word` anywhere). */
export function suggestible(value: string, commandRunning: boolean): boolean {
  if (value === "" || /\s/.test(value)) return false;
  if (value.startsWith("'")) return value.length > 1;
  if (commandRunning) return false;
  // Coordinates, numbers and LISP expressions are not command names.
  return /^[_.-]?[a-z]/i.test(value);
}

/**
 * Commands matching what is typed, best first: the exact id or alias, then id and alias prefixes,
 * then label words. Sub-form ids (`circle.2p`) only when the query has a dot.
 */
export function suggest(
  value: string,
  commands: readonly CommandInfo[],
  limit = SUGGESTION_LIMIT,
): Suggestion[] {
  const transparent = value.startsWith("'");
  const raw = transparent ? value.slice(1) : value;
  // `_LINE` (the untranslated form) and `-LAYER` (the command-line variant) are typed as written.
  const query = raw.replace(/^_/, "").toLowerCase();
  if (query === "") return [];
  const dotted = query.includes(".");
  const ranked: Array<{ rank: number; s: Suggestion }> = [];
  for (const command of commands) {
    if (!dotted && command.id.includes(".")) continue;
    const id = command.id.toLowerCase();
    const alias = command.aliases.find((a) => a.toLowerCase() === query) ?? null;
    const aliasPrefix = command.aliases.find((a) => a.toLowerCase().startsWith(query)) ?? null;
    const words = command.label.toLowerCase().split(/[^a-z0-9]+/);
    let rank: number;
    let matched: string | null = null;
    if (id === query) rank = 0;
    else if (alias !== null) {
      rank = 1;
      matched = alias;
    } else if (id.startsWith(query)) rank = 2;
    else if (aliasPrefix !== null) {
      rank = 3;
      matched = aliasPrefix;
    } else if (words.some((w) => w.startsWith(query))) rank = 4;
    else continue;
    ranked.push({ rank, s: { text: `${transparent ? "'" : ""}${command.id}`, command, alias: matched } });
  }
  ranked.sort(
    (a, b) =>
      a.rank - b.rank ||
      a.s.command.id.length - b.s.command.id.length ||
      a.s.command.id.localeCompare(b.s.command.id),
  );
  return ranked.slice(0, limit).map((r) => r.s);
}

/**
 * The prompt line split around its keyword list (`… or [Undo/Close] <0.5>:`), so the keywords can be
 * clickable while the rest stays exactly as the engine wrote it. `null` when the text has no list.
 */
export function splitKeywords(
  text: string,
  keywords: readonly string[],
): { before: string; keywords: readonly string[]; after: string } | null {
  if (keywords.length === 0) return null;
  const list = `[${keywords.join("/")}]`;
  const at = text.lastIndexOf(list);
  if (at < 0) return null;
  return { before: text.slice(0, at), keywords, after: text.slice(at + list.length) };
}
