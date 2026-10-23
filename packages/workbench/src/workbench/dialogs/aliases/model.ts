import type { CommandInfo, JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, type JsonObject, str } from "../common/json.ts";

/** An alias and the command it stands for. */
export interface AliasEntry {
  alias: string;
  command: string;
}

/** The person's aliases in an `aliasedit` answer, sorted by alias. */
export function userAliasesFromEngine(answer: JsonValue): AliasEntry[] {
  const aliases = asObject(asObject(answer).aliases);
  return Object.entries(aliases)
    .map(([alias, command]) => ({ alias, command: str(command) }))
    .filter((a) => a.alias !== "" && a.command !== "")
    .sort((a, b) => a.alias.localeCompare(b.alias));
}

/** The warnings of an `aliasedit` answer (a loaded file's problems). */
export function warningsFromEngine(answer: JsonValue): string[] {
  return asArray(asObject(answer).warnings).filter((w): w is string => typeof w === "string");
}

/** The aliases the engine's commands come with, sorted by alias (the same alias of two commands: the first wins). */
export function builtInAliases(commands: readonly CommandInfo[]): AliasEntry[] {
  const seen = new Set<string>();
  const out: AliasEntry[] = [];
  for (const c of commands) {
    for (const a of c.aliases) {
      const key = a.toLowerCase();
      if (key === "" || seen.has(key)) continue;
      seen.add(key);
      out.push({ alias: key, command: c.id });
    }
  }
  return out.sort((a, b) => a.alias.localeCompare(b.alias));
}

/** An alias as typed: one word, no spaces; stored in lower case as the engine keeps it. */
export function normalizeAlias(text: string): string {
  return text.trim().toLowerCase();
}

export function validAlias(text: string): boolean {
  const alias = normalizeAlias(text);
  return alias !== "" && !/\s/.test(alias) && alias.length <= 64;
}

/**
 * The `aliasedit` call that turns the aliases `before` into `after` (`null` when they are the same):
 * `set` for the new and the changed, `remove` for the missing.
 */
export function aliasChanges(before: readonly AliasEntry[], after: readonly AliasEntry[]): JsonObject | null {
  const was = new Map(before.map((a) => [a.alias, a.command]));
  const now = new Map(after.map((a) => [normalizeAlias(a.alias), a.command]));
  const set: JsonObject = {};
  for (const [alias, command] of now) if (was.get(alias) !== command) set[alias] = command;
  const remove = [...was.keys()].filter((alias) => !now.has(alias));
  const params: JsonObject = {};
  if (Object.keys(set).length > 0) params.set = set;
  if (remove.length > 0) params.remove = remove;
  return Object.keys(params).length === 0 ? null : params;
}

/** The aliases as the text of a `.pgp` file (`ALIAS, *COMMAND` lines). */
export function pgpText(aliases: readonly AliasEntry[]): string {
  return `${aliases.map((a) => `${a.alias.toUpperCase()}, *${a.command.toUpperCase()}`).join("\n")}\n`;
}
