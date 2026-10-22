import type { CommandInfo } from "@bidcad/engine-client";
import type { ModeName } from "../statusbar/modes.ts";

/** What a key press does. */
export type ShortcutAction =
  | { kind: "mode"; mode: ModeName }
  | { kind: "history" }
  | { kind: "file"; action: "new" | "open" | "save" | "saveAs" }
  | { kind: "command"; id: string; interactive: boolean };

/** Function keys of the desktop drafting convention. */
export const FUNCTION_KEYS: Readonly<Record<string, ShortcutAction>> = {
  F2: { kind: "history" },
  F3: { kind: "mode", mode: "OSNAP" },
  F7: { kind: "mode", mode: "GRID" },
  F8: { kind: "mode", mode: "ORTHO" },
  F9: { kind: "mode", mode: "SNAP" },
  F10: { kind: "mode", mode: "POLAR" },
  F11: { kind: "mode", mode: "OTRACK" },
  F12: { kind: "mode", mode: "DYN" },
};

/** File shortcuts run the workbench's file actions (pickers, downloads, the host bridge). */
const FILE_KEYS: Readonly<Record<string, ShortcutAction>> = {
  "Ctrl+N": { kind: "file", action: "new" },
  "Ctrl+O": { kind: "file", action: "open" },
  "Ctrl+S": { kind: "file", action: "save" },
  "Ctrl+Shift+S": { kind: "file", action: "saveAs" },
};

/** Extra chords of the desktop convention that the registry does not list. */
const EXTRA_COMMANDS: Readonly<Record<string, string>> = {
  "Ctrl+Y": "redo",
};

/** Chords that always edit the text while a text field (the command line) has focus. */
const TEXT_CLIPBOARD = new Set(["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X", "Delete"]);
/** Chords that edit the text only while it is not empty (empty: they undo and redo the drawing). */
const TEXT_UNDO = new Set(["Ctrl+Z", "Ctrl+Shift+Z", "Ctrl+Y"]);

/** Where the key was pressed: `null` outside text fields, else whether the field is empty. */
export type TextFieldState = { empty: boolean } | null;

interface KeyLike {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

/** A key press as a chord name (`Ctrl+Shift+Z`, `F8`, `Delete`); Ctrl and Cmd are the same key. */
export function chordOf(e: KeyLike): string {
  const key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  parts.push(key);
  return parts.join("+");
}

/** A registry shortcut (`Cmd+Shift+Z`) as a chord name (`Ctrl+Shift+Z`). */
export function normalizeChord(shortcut: string): string {
  const parts = shortcut.split("+").map((p) => p.trim());
  const key = parts.pop() ?? "";
  const mods = new Set(parts.map((p) => (p === "Cmd" || p === "Meta" ? "Ctrl" : p)));
  return [
    ...(["Ctrl", "Alt", "Shift"] as const).filter((m) => mods.has(m)),
    key.length === 1 ? key.toUpperCase() : key,
  ].join("+");
}

/**
 * What a key press does in the workbench, or `null` when it is not a shortcut. Function keys always
 * work; chords that edit text are left to the command line while it has focus (undo and redo only
 * while it holds text, as at the desktop command line).
 */
export function resolveShortcut(
  e: KeyLike,
  commands: readonly CommandInfo[],
  textField: TextFieldState,
): ShortcutAction | null {
  const fn = FUNCTION_KEYS[e.key];
  if (fn !== undefined && !e.ctrlKey && !e.metaKey && !e.altKey) return fn;
  const chord = chordOf(e);
  if (textField !== null && (TEXT_CLIPBOARD.has(chord) || (TEXT_UNDO.has(chord) && !textField.empty))) {
    return null;
  }
  const file = FILE_KEYS[chord];
  if (file !== undefined) return file;
  // Plain keys (other than Delete and function keys) are typing, never shortcuts.
  if (!(e.ctrlKey || e.metaKey || e.altKey) && e.key !== "Delete" && !/^F\d{1,2}$/.test(e.key)) return null;
  const extra = EXTRA_COMMANDS[chord];
  const info =
    commands.find((c) => typeof c.shortcut === "string" && normalizeChord(c.shortcut) === chord) ??
    (extra === undefined ? undefined : commands.find((c) => c.id === extra));
  // Not `enabled`: the registry's copy is from when it was fetched; the engine refuses what it must.
  if (info === undefined) return null;
  // Function keys toggle or cycle at once (F5: next isometric plane); chords start the command.
  return { kind: "command", id: info.id, interactive: info.interactive && !/^F\d{1,2}$/.test(e.key) };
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
