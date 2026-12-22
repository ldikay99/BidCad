import { describe, expect, it } from "vitest";
import { command, doc, prompt } from "../../../test/engine.ts";
import { layer } from "../../../test/tables.ts";
import {
  buildContextMenu,
  type ContextEntry,
  type ContextItem,
  commandIds,
  type MenuSnapshot,
  recentCommands,
} from "./model.ts";

const REGISTRY = [
  command("erase", "Erase"),
  command("move", "Move"),
  command("copy", "Copy"),
  command("scale", "Scale"),
  command("rotate", "Rotate"),
  command("draworder.front", "Bring to Front"),
  command("draworder.back", "Send to Back"),
  command("draworder.above", "Bring Above Objects"),
  command("draworder.under", "Send Under Objects"),
  command("line", "Line", { aliases: ["l"] }),
  command("circle", "Circle", { aliases: ["c"] }),
  command("cutclip", "Cut", { interactive: false }),
  command("copybase", "Copy with Base Point", { interactive: false }),
  command("pasteblock", "Paste as Block", { interactive: false }),
  command("pasteorig", "Paste to Original Coordinates", { interactive: false }),
  command("copyclip", "Copy", { interactive: false }),
  command("pasteclip", "Paste", { interactive: false, enabled: false, disabledReason: "clipboard is empty" }),
  command("u", "Undo", { interactive: false, shortcut: "Cmd+Z" }),
  command("redo", "Redo", { interactive: false }),
  command("pan", "Pan", { aliases: ["p"] }),
  command("zoom", "Zoom", { aliases: ["z"] }),
  command("qselect", "Quick Select...", { interactive: false }),
  command("find", "Find...", { interactive: false }),
  command("qpmode", "Quick Properties", { interactive: false }),
  command("layiso", "Isolate Layer", { interactive: false }),
  command("layuniso", "Unisolate Layer", { interactive: false }),
  command("layoff", "Layer Off"),
  command("layon", "Turn All Layers On", { interactive: false }),
  command("pagesetup", "Page Setup Manager...", { interactive: false }),
  command("isolateobjects", "Isolate Objects"),
  command("hideobjects", "Hide Objects"),
  command("unisolateobjects", "End Object Isolation", { interactive: false }),
];

function snapshot(patch: Partial<MenuSnapshot> = {}): MenuSnapshot {
  return {
    ready: true,
    hasDoc: true,
    commands: REGISTRY,
    selection: 0,
    running: null,
    prompt: null,
    recall: [],
    docs: [doc(0, "Plan.dxf"), doc(1, "Site.dxf")],
    activeDoc: 0,
    layouts: [
      { name: "Model", tabOrder: 0 },
      { name: "Layout1", tabOrder: 1 },
    ],
    layers: [layer("0"), layer("Walls")],
    currentLayer: "0",
    ...patch,
  };
}

/** Item keys, nested keys joined with `>`; separators leave out. */
function keys(entries: readonly ContextEntry[]): string[] {
  return entries.flatMap((e) =>
    e.kind === "separator"
      ? []
      : e.kind === "submenu"
        ? [e.key, ...keys(e.entries).map((k) => `${e.key}>${k}`)]
        : [e.key],
  );
}

function item(entries: readonly ContextEntry[], key: string): ContextItem {
  for (const e of entries) {
    if (e.kind === "item" && e.key === key) return e;
    if (e.kind === "submenu") {
      const found = e.entries.find((x): x is ContextItem => x.kind === "item" && x.key === key);
      if (found) return found;
    }
  }
  throw new Error(`no item ${key}`);
}

describe("canvas menus", () => {
  it("idle: repeat, recent input, clipboard, isolate, undo and redo, pan and zoom, quick select, find, options", () => {
    const menu = buildContextMenu({ kind: "canvas" }, snapshot({ recall: ["line"] }));
    expect(keys(menu).filter((k) => !k.includes(">"))).toEqual([
      "repeat",
      "recent",
      "clipboard",
      "isolate",
      "cmd:u",
      "cmd:redo",
      "cmd:pan",
      "cmd:zoom",
      "cmd:qselect",
      "cmd:find",
      "options",
    ]);
    expect(item(menu, "repeat").action).toEqual({ type: "enter" });
    expect(item(menu, "options").action).toEqual({ type: "dialog", request: { kind: "options" } });
  });

  it("idle: clipboard items follow the registry's enabled state", () => {
    const menu = buildContextMenu({ kind: "canvas" }, snapshot());
    expect(item(menu, "cmd:cutclip").enabled).toBe(true);
    expect(item(menu, "cmd:pasteclip").enabled).toBe(false);
    expect(item(menu, "cmd:u").shortcut).toBe("Ctrl+Z");
  });

  it("idle: Repeat needs a drawing and something typed before", () => {
    expect(item(buildContextMenu({ kind: "canvas" }, snapshot()), "repeat").enabled).toBe(false);
    expect(item(buildContextMenu({ kind: "canvas" }, snapshot({ recall: ["line"] })), "repeat").enabled).toBe(
      true,
    );
    expect(
      item(buildContextMenu({ kind: "canvas" }, snapshot({ recall: ["line"], hasDoc: false })), "repeat")
        .enabled,
    ).toBe(false);
  });

  it("with a selection: erase, move, copy, scale, rotate, draw order, deselect, properties, quick properties", () => {
    const menu = buildContextMenu({ kind: "canvas" }, snapshot({ selection: 2 }));
    expect(keys(menu).filter((k) => !k.includes(">"))).toEqual([
      "cmd:erase",
      "cmd:move",
      "cmd:copy",
      "cmd:scale",
      "cmd:rotate",
      "draworder",
      "clipboard",
      "layers",
      "deselect",
      "properties",
      "cmd:qpmode",
    ]);
    const order = menu.find((e) => e.kind === "submenu" && e.key === "draworder");
    expect(
      order?.kind === "submenu" &&
        order.entries.map((e) => e.kind === "item" && e.action.type === "command" && e.action.id),
    ).toEqual(["draworder.front", "draworder.back", "draworder.above", "draworder.under"]);
    expect(item(menu, "deselect").action).toEqual({ type: "deselect" });
    expect(item(menu, "cmd:erase").action).toEqual({ type: "command", id: "erase", interactive: true });
  });

  it("with a selection: its layers are hidden or isolated at once, and all can be shown again", () => {
    const shown = buildContextMenu({ kind: "canvas" }, snapshot({ selection: 2 }));
    expect(item(shown, "cmd:layoff").action).toEqual({ type: "command", id: "layoff", interactive: false });
    expect(item(shown, "cmd:layiso").action).toEqual({ type: "command", id: "layiso", interactive: false });
    expect(item(shown, "showAllLayers").enabled).toBe(false);
    const layers = snapshot({ selection: 2 }).layers.map((l) => ({ ...l, on: false }));
    const hidden = buildContextMenu({ kind: "canvas" }, snapshot({ selection: 2, layers }));
    expect(item(hidden, "showAllLayers").action).toEqual({ type: "showAllLayers" });
    expect(item(hidden, "showAllLayers").enabled).toBe(layers.length > 0);
  });

  it("during a command: Enter, Cancel, the prompt's keywords and the snap overrides", () => {
    const p = prompt("LINE", "Specify next point", { keywords: ["Undo", "Close"] }).active;
    const menu = buildContextMenu({ kind: "canvas" }, snapshot({ running: "LINE", prompt: p, selection: 3 }));
    expect(keys(menu).filter((k) => !k.includes(">"))).toEqual([
      "enter",
      "cancel",
      "kw:Undo",
      "kw:Close",
      "snap",
      "cmd:pan",
      "cmd:zoom",
    ]);
    expect(item(menu, "kw:Close").action).toEqual({ type: "keyword", keyword: "Close" });
    const snap = menu.find((e) => e.kind === "submenu" && e.key === "snap");
    const words =
      snap?.kind === "submenu"
        ? snap.entries.flatMap((e) => (e.kind === "item" && e.action.type === "snap" ? [e.action.word] : []))
        : [];
    expect(words).toEqual([
      "_endpoint",
      "_midpoint",
      "_center",
      "_gcenter",
      "_node",
      "_quadrant",
      "_intersection",
      "_extension",
      "_insertion",
      "_perpendicular",
      "_tangent",
      "_nearest",
      "_apparent",
      "_parallel",
      "_none",
    ]);
  });

  it("during a command: snap overrides need a prompt that takes a point", () => {
    const text = prompt("TEXT", "Enter text", { text: true }).active;
    const menu = buildContextMenu({ kind: "canvas" }, snapshot({ running: "TEXT", prompt: text }));
    const snap = menu.find((e) => e.kind === "submenu" && e.key === "snap");
    expect(snap?.kind === "submenu" && snap.enabled).toBe(false);
  });
});

describe("other places", () => {
  it("command line: recent commands, copy history, options", () => {
    const menu = buildContextMenu(
      { kind: "commandLine" },
      snapshot({ recall: ["line", "0,0", "circle", "line"] }),
    );
    expect(keys(menu)).toEqual([
      "recentCommands",
      "recentCommands>recent:line",
      "recentCommands>recent:circle",
      "copyHistory",
      "options",
    ]);
    expect(item(menu, "copyHistory").action).toEqual({ type: "copyHistory" });
  });

  it("file tab: new, open, save, save as, close, close all, close others for that drawing", () => {
    const menu = buildContextMenu({ kind: "fileTab", index: 1 }, snapshot());
    expect(keys(menu)).toEqual(["new", "open", "save", "saveAs", "close", "closeAll", "closeOthers"]);
    expect(item(menu, "close").action).toEqual({ type: "doc", op: "close", index: 1 });
    expect(item(menu, "closeOthers").enabled).toBe(true);
    const single = buildContextMenu({ kind: "fileTab", index: 0 }, snapshot({ docs: [doc(0, "Plan.dxf")] }));
    expect(item(single, "closeOthers").enabled).toBe(false);
  });

  it("layout tab: new, rename, delete, page setup; model space can be neither renamed nor deleted", () => {
    const layout = buildContextMenu({ kind: "layoutTab", name: "Layout1" }, snapshot());
    expect(keys(layout)).toEqual(["newLayout", "renameLayout", "deleteLayout", "cmd:pagesetup"]);
    expect(item(layout, "renameLayout").enabled).toBe(true);
    // The drawing keeps at least one layout besides Model: the last one stays.
    expect(item(layout, "deleteLayout").enabled).toBe(false);
    const model = buildContextMenu({ kind: "layoutTab", name: "Model" }, snapshot());
    expect(item(model, "renameLayout").enabled).toBe(false);
    expect(item(model, "newLayout").enabled).toBe(true);
  });

  it("layers palette: new, delete, set current, isolate and the manager", () => {
    const menu = buildContextMenu({ kind: "layers", name: "Walls" }, snapshot({ selection: 1 }));
    expect(keys(menu)).toEqual([
      "newLayer",
      "deleteLayer",
      "setCurrent",
      "cmd:layiso",
      "cmd:layuniso",
      "cmd:layon",
      "manager",
    ]);
    expect(item(menu, "newLayer").action).toEqual({ type: "layer", op: "new", name: "Layer1" });
    expect(item(menu, "deleteLayer").action).toEqual({ type: "layer", op: "delete", name: "Walls" });
    expect(item(menu, "setCurrent").action).toEqual({ type: "layer", op: "current", name: "Walls" });
    expect(item(menu, "cmd:layiso").enabled).toBe(true);
    const current = buildContextMenu({ kind: "layers", name: "0" }, snapshot());
    expect(item(current, "setCurrent").enabled).toBe(false);
    expect(item(current, "deleteLayer").enabled).toBe(false);
    expect(item(current, "cmd:layiso").enabled).toBe(false);
    const empty = buildContextMenu({ kind: "layers", name: null }, snapshot());
    expect(item(empty, "setCurrent").enabled).toBe(false);
    expect(item(empty, "newLayer").enabled).toBe(true);
  });

  it("properties palette: quick select and quick properties", () => {
    const menu = buildContextMenu({ kind: "properties" }, snapshot());
    expect(keys(menu)).toEqual(["cmd:qselect", "cmd:qpmode"]);
  });

  it("is all disabled while the engine is not ready", () => {
    const menu = buildContextMenu({ kind: "canvas" }, snapshot({ ready: false }));
    expect(menu.flatMap((e) => (e.kind === "item" ? [e.enabled] : []))).not.toContain(true);
  });
});

describe("helpers", () => {
  it("recentCommands keeps typed commands (ids and aliases), newest first, each once", () => {
    const registry = [
      command("line", "Line", { aliases: ["l"] }),
      command("circle", "Circle", { aliases: ["c"] }),
      command("zoom", "Zoom", { aliases: ["z"] }),
    ];
    expect(recentCommands(["line", "0,0", "c", "z", "line", "zoom", "frobnicate"], registry)).toEqual([
      "zoom",
      "line",
      "z",
      "c",
    ]);
    expect(recentCommands(["line", "circle", "zoom"], registry, 2)).toEqual(["zoom", "circle"]);
  });

  it("every command the menus run is in the registry the tests use", () => {
    const all = (["canvas", "commandLine"] as const).flatMap((kind) =>
      commandIds(buildContextMenu({ kind }, snapshot({ selection: 1 }))),
    );
    const known = new Set(REGISTRY.map((c) => c.id));
    expect(all.filter((id) => !known.has(id))).toEqual([]);
  });
});
