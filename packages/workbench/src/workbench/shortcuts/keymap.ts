import type { CommandInfo } from "@bidcad/engine-client";
import { MODES, type ModeName } from "../statusbar/modes.ts";

/** What a key press does. */
export type ShortcutAction =
  | { kind: "mode"; mode: ModeName }
  | { kind: "history" }
  | { kind: "file"; action: FileAction }
  | { kind: "command"; id: string; interactive: boolean }
  /** Shift+Space: list the overlapping objects under the cursor (selection cycling). */
  | { kind: "cycle" };

export type FileAction = "new" | "open" | "save" | "saveAs";

/**
 * A shortcut's action as stored in the keymap and in the person's customizations:
 * `mode:ORTHO`, `history`, `file:save`, `command:<registry id>`, `selection:cycle`.
 */
export type ActionId = string;

/** Where a binding comes from: the built-in keymap, the engine's registry, or the person. */
export type BindingSource = "default" | "registry" | "user";

export interface Binding {
  chord: string;
  action: ActionId;
  source: BindingSource;
}

/** Chords the person rebinds (`null`: the chord does nothing). */
export type KeymapOverrides = Readonly<Record<string, ActionId | null>>;

const FILE_ACTIONS: readonly FileAction[] = ["new", "open", "save", "saveAs"];

/**
 * The built-in keymap (the desktop drafting convention): function keys toggle the drafting modes, Ctrl
 * chords run the file actions and the edit commands, Delete erases the selection, Shift+Space cycles
 * through overlapping objects. The registry adds the shortcuts of its commands on free chords. New
 * drawing is Alt+N: a browser tab never receives Ctrl+N (it opens a browser window).
 */
export const DEFAULT_BINDINGS: Readonly<Record<string, ActionId>> = {
  F1: "command:help.commands",
  F2: "history",
  F3: "mode:OSNAP",
  F7: "mode:GRID",
  F8: "mode:ORTHO",
  F9: "mode:SNAP",
  F10: "mode:POLAR",
  F11: "mode:OTRACK",
  F12: "mode:DYN",
  "Alt+N": "file:new",
  "Ctrl+O": "file:open",
  "Ctrl+S": "file:save",
  "Ctrl+Shift+S": "file:saveAs",
  "Ctrl+Z": "command:u",
  "Ctrl+Y": "command:redo",
  "Ctrl+Shift+Z": "command:redo",
  "Ctrl+C": "command:copyclip",
  "Ctrl+X": "command:cutclip",
  "Ctrl+V": "command:pasteclip",
  "Ctrl+A": "command:selectall",
  "Ctrl+P": "command:plot",
  Delete: "command:erase.selection",
  "Shift+Space": "selection:cycle",
};

/** Keys with a fixed meaning in the focus model (listed, never rebound). */
export const FIXED_KEYS: Readonly<Record<string, string>> = {
  Escape: "Cancel the command; at Command: clear the selection",
  Enter: "Submit the command line; at Command: repeat the last command",
  Space: "Submit the command line; at Command: repeat the last command",
  Tab: "Next dynamic input field",
};

/**
 * Chords a page cannot take from the browser (new window, close tab, next tab…), or that the command
 * line needs for its own text: binding them would never work or would break typing.
 */
export const RESERVED_CHORDS: ReadonlySet<string> = new Set([
  "Ctrl+N",
  "Ctrl+W",
  "Ctrl+T",
  "Ctrl+Shift+N",
  "Ctrl+Shift+T",
  "Ctrl+Shift+W",
  "Ctrl+Tab",
  "Ctrl+Shift+Tab",
  "Alt+F4",
  "Escape",
  "Enter",
  "Space",
  "Tab",
  "Shift+Tab",
  "Backspace",
]);

/**
 * Where the desktop convention puts a command on a chord the browser keeps (Ctrl+N opens a browser window,
 * Ctrl+W closes the tab), the workbench binds and shows this browser-safe chord instead.
 */
export const BROWSER_SAFE_CHORDS: Readonly<Record<string, string>> = {
  "Ctrl+N": "Alt+N",
  "Ctrl+W": "Alt+W",
};

/** A chord as the workbench binds and shows it: a browser-reserved chord becomes its browser-safe one. */
export function browserSafeChord(chord: string): string {
  return Object.hasOwn(BROWSER_SAFE_CHORDS, chord) ? (BROWSER_SAFE_CHORDS[chord] ?? chord) : chord;
}

/** Chords that always edit the text while a text field (the command line) has focus. */
const TEXT_CLIPBOARD = new Set(["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Delete"]);
/** Chords that edit the text only while it is not empty (empty: they undo and redo the drawing). */
const TEXT_UNDO = new Set(["Ctrl+Z", "Ctrl+Shift+Z", "Ctrl+Y"]);

/** Where the key was pressed: `null` outside text fields, else whether the field is empty. */
export type TextFieldState = { empty: boolean } | null;

interface KeyLike {
  key: string;
  /** The physical key (`KeyN`): names the key when Alt (Option) turns `key` into another character. */
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

function keyName(key: string): string {
  if (key === " ") return "Space";
  return key.length === 1 ? key.toUpperCase() : key;
}

/** A key press as a chord name (`Ctrl+Shift+Z`, `F8`, `Delete`, `Shift+Space`); Ctrl and Cmd are one key. */
export function chordOf(e: KeyLike): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  // Option+N on a Mac types "˜" (or a dead key): the chord is still Alt+N.
  const physical = e.altKey && e.code !== undefined ? /^(?:Key([A-Z])|Digit(\d))$/.exec(e.code) : null;
  parts.push(physical !== null ? (physical[1] ?? physical[2] ?? "") : keyName(e.key));
  return parts.join("+");
}

/** A registry shortcut (`Cmd+Shift+Z`) or a typed chord as a chord name (`Ctrl+Shift+Z`). */
export function normalizeChord(shortcut: string): string {
  const parts = shortcut.split("+").map((p) => p.trim());
  const key = parts.pop() ?? "";
  const mods = new Set(
    parts.map((p) => {
      const m = p.toLowerCase();
      if (m === "cmd" || m === "meta" || m === "ctrl" || m === "control") return "Ctrl";
      if (m === "alt" || m === "option") return "Alt";
      if (m === "shift") return "Shift";
      return p;
    }),
  );
  const name = key === "" && shortcut.endsWith("+") ? "+" : key;
  return [
    ...(["Ctrl", "Alt", "Shift"] as const).filter((m) => mods.has(m)),
    name.length === 1 ? name.toUpperCase() : name,
  ].join("+");
}

/** Function keys (`F1`–`F12`, with or without modifiers). */
function isFunctionKey(key: string): boolean {
  return /^F\d{1,2}$/.test(key);
}

/** A chord a person can bind: a function key, Delete, or a key with Ctrl or Alt (Shift+Space too). */
export function isBindable(chord: string): boolean {
  const parts = chord.split("+");
  const key = parts[parts.length - 1] ?? "";
  const mods = parts.slice(0, -1);
  if (key === "") return false;
  if (isFunctionKey(key) || key === "Delete" || chord === "Shift+Space") return true;
  return mods.includes("Ctrl") || mods.includes("Alt");
}

/** Whether an action id names something the workbench can do. */
export function isActionId(id: unknown): id is ActionId {
  if (typeof id !== "string" || id.length === 0 || id.length > 256) return false;
  if (id === "history" || id === "selection:cycle") return true;
  const [kind, rest] = [id.slice(0, id.indexOf(":")), id.slice(id.indexOf(":") + 1)];
  if (kind === "mode") return MODES.some((m) => m.mode === rest);
  if (kind === "file") return (FILE_ACTIONS as readonly string[]).includes(rest);
  if (kind === "command") return /^[-a-z0-9_.']{1,128}$/i.test(rest);
  return false;
}

/**
 * Every binding: the built-in keymap, then the registry's shortcuts on chords still free, then the
 * person's overrides (a `null` override unbinds the chord).
 */
export function buildKeymap(
  commands: readonly CommandInfo[],
  overrides: KeymapOverrides = {},
): ReadonlyMap<string, Binding> {
  const map = new Map<string, Binding>();
  for (const [chord, action] of Object.entries(DEFAULT_BINDINGS)) {
    map.set(chord, { chord, action, source: "default" });
  }
  for (const c of commands) {
    if (typeof c.shortcut !== "string" || c.shortcut === "") continue;
    const chord = browserSafeChord(normalizeChord(c.shortcut));
    if (RESERVED_CHORDS.has(chord)) continue;
    if (!map.has(chord)) map.set(chord, { chord, action: `command:${c.id}`, source: "registry" });
  }
  for (const [chord, action] of Object.entries(overrides)) {
    if (action === null) map.delete(chord);
    else if (isActionId(action)) map.set(chord, { chord, action, source: "user" });
  }
  return map;
}

/** The action an id names, with what the registry says about its command (`null`: unknown). */
export function actionOf(id: ActionId, commands: readonly CommandInfo[]): ShortcutAction | null {
  if (id === "history") return { kind: "history" };
  if (id === "selection:cycle") return { kind: "cycle" };
  const at = id.indexOf(":");
  const kind = id.slice(0, at);
  const rest = id.slice(at + 1);
  if (kind === "mode") {
    const spec = MODES.find((m) => m.mode === rest);
    return spec === undefined ? null : { kind: "mode", mode: spec.mode };
  }
  if (kind === "file") {
    const action = FILE_ACTIONS.find((a) => a === rest);
    return action === undefined ? null : { kind: "file", action };
  }
  if (kind === "command") {
    const info = commands.find((c) => c.id === rest);
    // Not `enabled`: the registry's copy is from when it was fetched; the engine refuses what it must.
    return info === undefined ? null : { kind: "command", id: info.id, interactive: info.interactive };
  }
  return null;
}

/**
 * What a key press does in the workbench, or `null` when it is not a shortcut. Function keys always
 * work; chords that edit text are left to the command line while it has focus (undo and redo only
 * while it holds text, as at the desktop command line); plain keys are typing.
 */
export function resolveShortcut(
  e: KeyLike,
  commands: readonly CommandInfo[],
  textField: TextFieldState,
  overrides: KeymapOverrides = {},
): ShortcutAction | null {
  const chord = chordOf(e);
  const fn = isFunctionKey(e.key);
  if (textField !== null && (TEXT_CLIPBOARD.has(chord) || (TEXT_UNDO.has(chord) && !textField.empty))) {
    return null;
  }
  const modified = e.ctrlKey || e.metaKey || e.altKey;
  if (!modified && !fn && e.key !== "Delete" && !(chord === "Shift+Space" && textField === null)) return null;
  const binding = buildKeymap(commands, overrides).get(chord);
  if (binding === undefined) return null;
  const action = actionOf(binding.action, commands);
  // Function keys toggle or cycle at once (F5: next isometric plane); chords start the command.
  if (action?.kind === "command" && fn) return { ...action, interactive: false };
  return action;
}

/** Why a chord cannot take an action. */
export type BindingProblem =
  /** It already runs another action (rebinding replaces it). */
  | { kind: "conflict"; chord: string; existing: Binding }
  /** The browser or the command line keeps it. */
  | { kind: "reserved"; chord: string }
  /** A plain key: it types at the command line. */
  | { kind: "typing"; chord: string }
  /** The action does not exist. */
  | { kind: "unknown"; chord: string };

/** What stands in the way of binding `chord` to `action` (`null`: nothing). */
export function checkBinding(
  keymap: ReadonlyMap<string, Binding>,
  chord: string,
  action: ActionId,
): BindingProblem | null {
  if (!isActionId(action)) return { kind: "unknown", chord };
  if (RESERVED_CHORDS.has(chord) || chord in FIXED_KEYS) return { kind: "reserved", chord };
  if (!isBindable(chord)) return { kind: "typing", chord };
  const existing = keymap.get(chord);
  if (existing !== undefined && existing.action !== action) return { kind: "conflict", chord, existing };
  return null;
}

/**
 * Bind `chord` to `action` in the person's overrides. A conflict is refused unless `replace` (then the
 * chord's previous action loses it). Returns the new overrides, or the problem.
 */
export function bind(
  commands: readonly CommandInfo[],
  overrides: KeymapOverrides,
  chord: string,
  action: ActionId,
  replace = false,
): { overrides: KeymapOverrides; problem: BindingProblem | null } {
  const name = normalizeChord(chord);
  const problem = checkBinding(buildKeymap(commands, overrides), name, action);
  if (problem !== null && !(problem.kind === "conflict" && replace)) return { overrides, problem };
  return { overrides: { ...overrides, [name]: action }, problem: null };
}

/** One row of the shortcuts list (a later Keyboard Shortcuts dialog shows these). */
export interface ShortcutRow extends Binding {
  /** Built-in or registry bindings of the same chord this row replaces. */
  replaces: readonly ActionId[];
}

/** Every binding with what it replaces, ordered by action then chord. */
export function listShortcuts(
  commands: readonly CommandInfo[],
  overrides: KeymapOverrides = {},
): ShortcutRow[] {
  const base = buildKeymap(commands);
  const rows: ShortcutRow[] = [];
  for (const b of buildKeymap(commands, overrides).values()) {
    const before = base.get(b.chord);
    rows.push({ ...b, replaces: before !== undefined && before.action !== b.action ? [before.action] : [] });
  }
  return rows.sort((a, b) => a.action.localeCompare(b.action) || a.chord.localeCompare(b.chord));
}

/**
 * Chords whose customized action hides another one (the person rebound a built-in or registry chord):
 * what the shortcuts list flags.
 */
export function findConflicts(
  commands: readonly CommandInfo[],
  overrides: KeymapOverrides = {},
): ShortcutRow[] {
  return listShortcuts(commands, overrides).filter((r) => r.replaces.length > 0);
}

/** A key that types a character (letters, digits, punctuation; AltGr combinations included). */
export function isPrintable(e: KeyLike): boolean {
  if ([...e.key].length !== 1) return false;
  if (e.metaKey) return false;
  // AltGr arrives as Ctrl+Alt on some systems and types a character.
  if (e.ctrlKey && !e.altKey) return false;
  if (e.altKey && !e.ctrlKey) return false;
  return true;
}
