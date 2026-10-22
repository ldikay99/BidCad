import { beforeEach, describe, expect, it } from "vitest";
import { COMMANDS } from "../../../test/engine.ts";
import { createShortcutStore, SHORTCUTS_STORAGE_KEY, sanitizeOverrides } from "./store.ts";

describe("keyboard customizations store", () => {
  beforeEach(() => localStorage.clear());

  it("persists bindings under bidcad:shortcuts and reports conflicts", () => {
    const store = createShortcutStore();
    expect(store.getState().bind(COMMANDS, "Ctrl+Z", "command:line")?.kind).toBe("conflict");
    expect(store.getState().bind(COMMANDS, "Ctrl+K", "command:zoom")).toBeNull();
    store.getState().unbind("F8");
    expect(store.getState().overrides).toEqual({ "Ctrl+K": "command:zoom", F8: null });
    expect(JSON.parse(localStorage.getItem(SHORTCUTS_STORAGE_KEY) ?? "{}").state.overrides).toEqual({
      "Ctrl+K": "command:zoom",
      F8: null,
    });
    store.getState().reset("F8");
    expect(store.getState().overrides).toEqual({ "Ctrl+K": "command:zoom" });
    store.getState().resetAll();
    expect(store.getState().overrides).toEqual({});
  });

  it("keeps only valid stored entries", () => {
    expect(
      sanitizeOverrides({
        overrides: {
          "Ctrl+K": "command:zoom",
          L: "command:line",
          "Ctrl+J": "nope",
          F9: null,
          "ctrl+q": "history",
        },
      }),
    ).toEqual({ "Ctrl+K": "command:zoom", F9: null });
    expect(sanitizeOverrides("junk")).toEqual({});
    expect(sanitizeOverrides({ overrides: [1, 2] })).toEqual({});
  });
});
