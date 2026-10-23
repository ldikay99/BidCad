import type { CommandInfo, JsonValue } from "@bidcad/engine-client";
import type { EngineSession } from "../../../engine/index.ts";
import { startsInteractively } from "../../menus/model.ts";
import { asObject, str } from "../common/json.ts";

/** What `help.about` reports: the product's name and the engine's version. */
export interface AboutInfo {
  product: string;
  version: string;
}

/** The product name the About box falls back to when the engine's answer lacks one. */
const PRODUCT = "BidCad";

/** Reads the `help.about` answer; a missing field falls back instead of throwing. */
export function aboutFromEngine(answer: JsonValue): AboutInfo {
  const o = asObject(answer);
  return { product: str(o.product, PRODUCT).trim() || PRODUCT, version: str(o.version).trim() };
}

export async function loadAbout(session: EngineSession): Promise<AboutInfo> {
  return aboutFromEngine(await session.runCommand("help.about", {}));
}

/** One row of the Command Reference: a command with everything the person can type or press for it. */
export interface ReferenceRow {
  id: string;
  /** English source text of the label (translated when shown). */
  label: string;
  /** Menu path (English source text), e.g. `["Draw", "Circle"]`; empty for commands without a menu. */
  menu: readonly string[];
  aliases: readonly string[];
  shortcut: string | null;
  /** `cmd.start` (prompts) rather than the JSON form when the row is chosen. */
  interactive: boolean;
  enabled: boolean;
  disabledReason: string | null;
}

/** The commands of the registry as reference rows, ordered by id (the order a person looks them up in). */
export function referenceRows(commands: readonly CommandInfo[]): ReferenceRow[] {
  return commands
    .map((c) => ({
      id: c.id,
      label: c.label,
      menu: c.menu,
      aliases: c.aliases,
      shortcut: c.shortcut,
      interactive: startsInteractively(c),
      enabled: c.enabled,
      disabledReason: c.disabledReason,
    }))
    .sort((a, b) => a.id.localeCompare(b.id));
}

/**
 * Rows that match every word of `query` (any case) in the id, an alias, the label (also translated) or the
 * menu path — the way `help.commands` filters. An empty query keeps everything.
 */
export function filterReference(
  rows: readonly ReferenceRow[],
  query: string,
  translate: (label: string) => string = (s) => s,
): ReferenceRow[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [...rows];
  return rows.filter((r) => {
    const hay =
      `${r.id} ${r.aliases.join(" ")} ${r.label} ${translate(r.label)} ${r.menu.join(" ")} ${r.shortcut ?? ""}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}
