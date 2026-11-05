import { FAKE_DRAFTING } from "@bidcad/engine-client/testing";
import { describe, expect, it } from "vitest";
import { COMMANDS, command } from "../../../test/engine.ts";
import { MODES, modeSpec, OSNAP_OFF } from "../statusbar/modes.ts";
import {
  bind,
  buildKeymap,
  checkBinding,
  chordOf,
  findConflicts,
  isActionId,
  isPrintable,
  listShortcuts,
  normalizeChord,
  RESERVED_CHORDS,
  resolveShortcut,
} from "./keymap.ts";
import { MODE_LABEL, modeMessage } from "./modeFeedback.ts";

function key(k: string, mods: Partial<{ ctrl: boolean; meta: boolean; shift: boolean; alt: boolean }> = {}) {
  return {
    key: k,
    ctrlKey: mods.ctrl ?? false,
    metaKey: mods.meta ?? false,
    shiftKey: mods.shift ?? false,
    altKey: mods.alt ?? false,
  };
}

describe("chords", () => {
  it("names key presses with Ctrl and Cmd as one key", () => {
    expect(chordOf(key("z", { ctrl: true }))).toBe("Ctrl+Z");
    expect(chordOf(key("z", { meta: true }))).toBe("Ctrl+Z");
    expect(chordOf(key("Z", { ctrl: true, shift: true }))).toBe("Ctrl+Shift+Z");
    expect(chordOf(key("F8"))).toBe("F8");
  });

  it("reads registry shortcuts", () => {
    expect(normalizeChord("Cmd+Shift+Z")).toBe("Ctrl+Shift+Z");
    expect(normalizeChord("Shift+Cmd+s")).toBe("Ctrl+Shift+S");
    expect(normalizeChord("Delete")).toBe("Delete");
  });
});

describe("shortcuts", () => {
  it("maps the function keys to the drafting modes and F2 to the history", () => {
    expect(resolveShortcut(key("F8"), COMMANDS, null)).toEqual({ kind: "mode", mode: "ORTHO" });
    expect(resolveShortcut(key("F3"), COMMANDS, null)).toEqual({ kind: "mode", mode: "OSNAP" });
    expect(resolveShortcut(key("F12"), COMMANDS, { empty: false })).toEqual({ kind: "mode", mode: "DYN" });
    expect(resolveShortcut(key("F2"), COMMANDS, null)).toEqual({ kind: "history" });
  });

  it("maps F1 to the command reference", () => {
    const registry = [...COMMANDS, command("help.commands", "Command Reference", { interactive: false })];
    expect(resolveShortcut(key("F1"), registry, null)).toEqual({
      kind: "command",
      id: "help.commands",
      interactive: false,
    });
    // An engine without the command has nothing to run.
    expect(resolveShortcut(key("F1"), COMMANDS, null)).toBeNull();
  });

  it("runs registry shortcuts, function keys at once", () => {
    expect(resolveShortcut(key("z", { ctrl: true }), COMMANDS, null)).toEqual({
      kind: "command",
      id: "u",
      interactive: false,
    });
    expect(resolveShortcut(key("y", { ctrl: true }), COMMANDS, null)).toMatchObject({ id: "redo" });
    expect(resolveShortcut(key("Delete"), COMMANDS, null)).toMatchObject({ id: "erase.selection" });
    expect(resolveShortcut(key("F5"), COMMANDS, null)).toEqual({
      kind: "command",
      id: "isoplane",
      interactive: false,
    });
  });

  it("routes file chords to the workbench's file actions", () => {
    expect(resolveShortcut(key("s", { ctrl: true }), COMMANDS, null)).toEqual({
      kind: "file",
      action: "save",
    });
    expect(resolveShortcut(key("S", { ctrl: true, shift: true }), COMMANDS, null)).toEqual({
      kind: "file",
      action: "saveAs",
    });
    expect(resolveShortcut(key("o", { meta: true }), COMMANDS, null)).toEqual({
      kind: "file",
      action: "open",
    });
  });

  it("leaves text editing to the command line", () => {
    for (const k of [
      key("c", { ctrl: true }),
      key("v", { ctrl: true }),
      key("a", { ctrl: true }),
      key("Delete"),
    ]) {
      expect(resolveShortcut(k, COMMANDS, { empty: true })).toBeNull();
    }
    // Undo edits the text while there is text, else it undoes the drawing (desktop behaviour).
    expect(resolveShortcut(key("z", { ctrl: true }), COMMANDS, { empty: false })).toBeNull();
    expect(resolveShortcut(key("z", { ctrl: true }), COMMANDS, { empty: true })).toMatchObject({ id: "u" });
  });

  it("never treats typing as a shortcut", () => {
    expect(resolveShortcut(key("l"), COMMANDS, null)).toBeNull();
    expect(resolveShortcut(key(" "), COMMANDS, null)).toBeNull();
    expect(resolveShortcut(key("q", { ctrl: true }), COMMANDS, null)).toBeNull();
  });

  it("knows printable keys (AltGr included)", () => {
    expect(isPrintable(key("a"))).toBe(true);
    expect(isPrintable(key("@", { ctrl: true, alt: true }))).toBe(true);
    expect(isPrintable(key("a", { ctrl: true }))).toBe(false);
    expect(isPrintable(key("Enter"))).toBe(false);
    expect(isPrintable(key("F1"))).toBe(false);
  });
});

describe("keymap", () => {
  it("binds the built-in keys and adds registry shortcuts on free chords", () => {
    const map = buildKeymap([...COMMANDS, command("zz", "Zz", { shortcut: "Cmd+Alt+K" })]);
    expect(map.get("F8")).toEqual({ chord: "F8", action: "mode:ORTHO", source: "default" });
    expect(map.get("Delete")?.action).toBe("command:erase.selection");
    expect(map.get("Shift+Space")?.action).toBe("selection:cycle");
    expect(map.get("Ctrl+Alt+K")).toEqual({ chord: "Ctrl+Alt+K", action: "command:zz", source: "registry" });
    // The registry's own Cmd+Z does not displace the built-in binding of the same chord.
    expect(map.get("Ctrl+Z")?.source).toBe("default");
  });

  it("detects conflicts and refuses keys that type or that the browser keeps", () => {
    const map = buildKeymap(COMMANDS);
    expect(checkBinding(map, "Ctrl+Z", "command:redo")).toMatchObject({
      kind: "conflict",
      existing: { action: "command:u" },
    });
    expect(checkBinding(map, "Ctrl+Z", "command:u")).toBeNull();
    expect(checkBinding(map, "Ctrl+K", "command:zoom")).toBeNull();
    expect(checkBinding(map, "L", "command:line")).toEqual({ kind: "typing", chord: "L" });
    expect(checkBinding(map, "Ctrl+W", "command:line")).toEqual({ kind: "reserved", chord: "Ctrl+W" });
    expect(checkBinding(map, "Escape", "command:line")).toEqual({ kind: "reserved", chord: "Escape" });
    expect(checkBinding(map, "Ctrl+K", "bogus")).toEqual({ kind: "unknown", chord: "Ctrl+K" });
  });

  it("applies the person's bindings, replacing a conflicting one only when asked", () => {
    const refused = bind(COMMANDS, {}, "Ctrl+Z", "command:line");
    expect(refused.problem?.kind).toBe("conflict");
    expect(refused.overrides).toEqual({});
    const replaced = bind(COMMANDS, {}, "cmd+z", "command:line", true);
    expect(replaced.problem).toBeNull();
    expect(replaced.overrides).toEqual({ "Ctrl+Z": "command:line" });
    expect(resolveShortcut(key("z", { ctrl: true }), COMMANDS, null, replaced.overrides)).toEqual({
      kind: "command",
      id: "line",
      interactive: true,
    });
    const added = bind(COMMANDS, {}, "Ctrl+Shift+L", "command:line");
    expect(added.overrides).toEqual({ "Ctrl+Shift+L": "command:line" });
    // A null override unbinds the chord.
    expect(resolveShortcut(key("F8"), COMMANDS, null, { F8: null })).toBeNull();
  });

  it("lists every shortcut and flags the ones a customization replaced", () => {
    const rows = listShortcuts(COMMANDS, { "Ctrl+Z": "command:line" });
    expect(rows.find((r) => r.chord === "F12")).toMatchObject({ action: "mode:DYN", source: "default" });
    const conflicts = findConflicts(COMMANDS, { "Ctrl+Z": "command:line", "Ctrl+K": "command:zoom" });
    expect(conflicts).toEqual([
      { chord: "Ctrl+Z", action: "command:line", source: "user", replaces: ["command:u"] },
    ]);
  });

  it("knows which ids name actions", () => {
    for (const id of ["history", "selection:cycle", "mode:ORTHO", "file:saveAs", "command:erase.selection"]) {
      expect(isActionId(id), id).toBe(true);
    }
    for (const id of ["", "mode:NOPE", "file:print", "command:", "cmd:line", 3, null]) {
      expect(isActionId(id), String(id)).toBe(false);
    }
  });

  it("names Shift+Space and resolves it only outside text fields", () => {
    expect(chordOf(key(" ", { shift: true }))).toBe("Shift+Space");
    expect(resolveShortcut(key(" ", { shift: true }), COMMANDS, null)).toEqual({ kind: "cycle" });
    expect(resolveShortcut(key(" ", { shift: true }), COMMANDS, { empty: true })).toBeNull();
  });
});

describe("drafting modes", () => {
  it("toggles each mode through its setting", () => {
    for (const spec of MODES) {
      const on = spec.isOn(FAKE_DRAFTING);
      const flipped = { ...FAKE_DRAFTING, ...spec.toggle(FAKE_DRAFTING) };
      expect(spec.isOn(flipped), spec.mode).toBe(!on);
    }
  });

  it("turns object snaps off with the OSMODE off bit, keeping the chosen snaps", () => {
    const osnap = modeSpec("OSNAP");
    expect(osnap.toggle(FAKE_DRAFTING)).toEqual({ osmode: FAKE_DRAFTING.osmode | OSNAP_OFF });
    expect(osnap.isOn({ ...FAKE_DRAFTING, osmode: FAKE_DRAFTING.osmode | OSNAP_OFF })).toBe(false);
  });
});

describe("browser-safe shortcuts (QA1-020)", () => {
  it("binds New to Alt+N, never to Ctrl+N, which a browser tab never receives", () => {
    expect(resolveShortcut(key("n", { alt: true }), COMMANDS, null)).toEqual({ kind: "file", action: "new" });
    expect(resolveShortcut(key("n", { ctrl: true }), COMMANDS, null)).toBeNull();
    expect(RESERVED_CHORDS.has("Ctrl+N")).toBe(true);
    expect(checkBinding(buildKeymap(COMMANDS), "Ctrl+N", "command:line")).toEqual({
      kind: "reserved",
      chord: "Ctrl+N",
    });
  });

  it("binds the registry's browser-safe chords as they are (the engine names Alt+W for Close)", () => {
    const registry = [...COMMANDS, command("close", "Close", { shortcut: "Alt+W", interactive: false })];
    const map = buildKeymap(registry);
    expect(map.get("Ctrl+W")).toBeUndefined();
    expect(map.get("Alt+W")).toMatchObject({ action: "command:close", source: "registry" });
    expect(resolveShortcut(key("w", { alt: true }), registry, null)).toEqual({
      kind: "command",
      id: "close",
      interactive: false,
    });
    expect(RESERVED_CHORDS.has("Alt+N")).toBe(false);
    expect(RESERVED_CHORDS.has("Alt+W")).toBe(false);
  });

  it("never binds a registry shortcut on a browser-reserved chord", () => {
    const registry = [...COMMANDS, command("close", "Close", { shortcut: "Cmd+W", interactive: false })];
    const map = buildKeymap(registry);
    expect(map.get("Ctrl+W")).toBeUndefined();
    expect([...map.values()].some((b) => b.action === "command:close")).toBe(false);
  });

  it("names Alt chords by the physical key (Option+N on a Mac types another character)", () => {
    expect(chordOf({ ...key("˜", { alt: true }), code: "KeyN" })).toBe("Alt+N");
    expect(chordOf({ ...key("Dead", { alt: true }), code: "KeyN" })).toBe("Alt+N");
    expect(chordOf({ ...key("¡", { alt: true }), code: "Digit1" })).toBe("Alt+1");
    // Without Alt the typed character names the key (keyboard layouts move letters).
    expect(chordOf({ ...key("z", { ctrl: true }), code: "KeyY" })).toBe("Ctrl+Z");
  });

  it("lists no browser-reserved chord among the shortcuts", () => {
    const registry = [...COMMANDS, command("close", "Close", { shortcut: "Cmd+W" })];
    const chords = listShortcuts(registry).map((b) => b.chord);
    for (const reserved of RESERVED_CHORDS) expect(chords, reserved).not.toContain(reserved);
  });
});

describe("drafting mode feedback (QA1-027)", () => {
  it("says the new state the way the engine's toggles do", () => {
    expect(modeMessage("ORTHO", true)).toBe("<Ortho on>");
    expect(modeMessage("GRID", false)).toBe("<Grid off>");
    for (const spec of MODES) expect(MODE_LABEL[spec.mode], spec.mode).toBeTruthy();
  });
});
