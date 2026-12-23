import type { CommandInfo } from "@bidcad/engine-client";
import { ONLY_DRAWING_ACTION } from "../../shell/onlyDrawing.ts";
import type { ActionId, ShortcutRow } from "../../shortcuts/keymap.ts";
import { MODES } from "../../statusbar/modes.ts";

/** The registry command a typed id or label names (any case); `undefined` for none. */
export function commandFromInput(text: string, commands: readonly CommandInfo[]): CommandInfo | undefined {
  const wanted = text.trim().toLowerCase();
  if (wanted === "") return undefined;
  return (
    commands.find((c) => c.id.toLowerCase() === wanted) ??
    commands.find((c) => c.label.toLowerCase() === wanted) ??
    commands.find((c) => c.aliases.some((a) => a.toLowerCase() === wanted))
  );
}

/** The names of the actions that are not engine commands, as source text for `t()`. */
export type FixedActionLabel =
  | "Command history"
  | "Cycle through overlapping objects"
  | "New drawing"
  | "Open a drawing"
  | "Save"
  | "Save As"
  | "Only the drawing";

const FIXED: Readonly<Record<string, FixedActionLabel>> = {
  history: "Command history",
  "selection:cycle": "Cycle through overlapping objects",
  "file:new": "New drawing",
  "file:open": "Open a drawing",
  "file:save": "Save",
  "file:saveAs": "Save As",
  [ONLY_DRAWING_ACTION]: "Only the drawing",
};

/** What an action id stands for: a fixed workbench action, a drafting mode, or an engine command. */
export type ActionKind =
  | { kind: "fixed"; label: FixedActionLabel }
  | { kind: "mode"; mode: string }
  | { kind: "command"; id: string; label: string };

export function describeAction(id: ActionId, commands: readonly CommandInfo[]): ActionKind {
  const fixed = Object.hasOwn(FIXED, id) ? FIXED[id] : undefined;
  if (fixed !== undefined) return { kind: "fixed", label: fixed };
  if (id.startsWith("mode:")) {
    const mode = id.slice(5);
    return { kind: "mode", mode: MODES.find((m) => m.mode === mode)?.mode ?? mode };
  }
  const commandId = id.startsWith("command:") ? id.slice(8) : id;
  const info = commands.find((c) => c.id === commandId);
  return { kind: "command", id: commandId, label: info?.label ?? commandId };
}

/** Rows whose chord, action id or label contains the filter text (any case). */
export function filterRows(
  rows: readonly ShortcutRow[],
  filter: string,
  label: (row: ShortcutRow) => string,
): ShortcutRow[] {
  const needle = filter.trim().toLowerCase();
  if (needle === "") return [...rows];
  return rows.filter(
    (r) =>
      r.chord.toLowerCase().includes(needle) ||
      r.action.toLowerCase().includes(needle) ||
      label(r).toLowerCase().includes(needle),
  );
}
