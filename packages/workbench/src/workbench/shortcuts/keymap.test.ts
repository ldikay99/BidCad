import { FAKE_DRAFTING } from "@bidcad/engine-client/testing";
import { describe, expect, it } from "vitest";
import { COMMANDS } from "../../../test/engine.ts";
import { MODES, modeSpec, OSNAP_OFF } from "../statusbar/modes.ts";
import { chordOf, isPrintable, normalizeChord, resolveShortcut } from "./keymap.ts";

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
