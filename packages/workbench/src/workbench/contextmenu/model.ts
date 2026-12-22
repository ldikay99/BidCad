import type { CommandInfo, DocSummary, LayerInfo, LayoutInfo, Prompt } from "@bidcad/engine-client";
import type { Half3d } from "@bidcad/protocol";
import type { IconName } from "@bidcad/ui-kit";
import type { DialogRequest } from "../dialogs/model.ts";
import { iconOf, shortcutText } from "../menus/model.ts";
import { nextLayerName } from "../palettes/format.ts";
import { SNAP_MODES, SNAP_NONE_WORD } from "../snap/modes.ts";

/** Where the shortcut menu was asked for. */
export type ContextTarget =
  /** `half`: which view, with the plan and the 3D view side by side. */
  | { readonly kind: "canvas"; readonly half?: Half3d }
  | { readonly kind: "commandLine" }
  | { readonly kind: "fileTab"; readonly index: number }
  /** A model or layout tab (`name` is the engine's: `Model` or a layout's name), or the empty tab strip. */
  | { readonly kind: "layoutTab"; readonly name: string | null }
  /** The Layers palette, on a layer row (`name`) or on empty space. */
  | { readonly kind: "layers"; readonly name: string | null }
  | { readonly kind: "properties" };

/** The words of the menus, by id (translated by `useContextLabels`). */
export type LabelId =
  | "repeat"
  | "recentInput"
  | "clipboard"
  | "cut"
  | "copy"
  | "paste"
  | "pasteBlock"
  | "pasteOriginal"
  | "copyBase"
  | "isolate"
  | "isolateObjects"
  | "hideObjects"
  | "endIsolation"
  | "undo"
  | "redo"
  | "pan"
  | "zoom"
  | "quickSelect"
  | "find"
  | "options"
  | "erase"
  | "move"
  | "copySelection"
  | "scale"
  | "rotate"
  | "drawOrder"
  | "bringToFront"
  | "sendToBack"
  | "bringAbove"
  | "sendUnder"
  | "deselectAll"
  | "properties"
  | "quickProperties"
  | "enter"
  | "cancel"
  | "snapOverrides"
  | "snapNone"
  | "recentCommands"
  | "copyHistory"
  | "newDrawing"
  | "open"
  | "save"
  | "saveAs"
  | "close"
  | "closeAll"
  | "closeOthers"
  | "newLayout"
  | "renameLayout"
  | "deleteLayout"
  | "pageSetup"
  | "newLayer"
  | "deleteLayer"
  | "setCurrent"
  | "isolateLayer"
  | "endLayerIsolation"
  | "layerManager"
  | "turnAllLayersOn"
  | "layers"
  | "hideLayers"
  | "onlyLayers"
  | "showAllLayers"
  | "showIn3d"
  | "showInPlan"
  | "swapSides"
  | "none";

/** What choosing an item does. Everything is a command or a workbench action; nothing is CAD logic. */
export type ContextAction =
  /** A registry command: `cmd.start` (or its JSON form), or its dialog when it has one. */
  | { readonly type: "command"; readonly id: string; readonly interactive: boolean }
  | { readonly type: "dialog"; readonly request: DialogRequest }
  /** Enter at the prompt (or the last command, at `Command:`). */
  | { readonly type: "enter" }
  | { readonly type: "cancel" }
  | { readonly type: "keyword"; readonly keyword: string }
  /** A one-shot object snap override: typed at the point prompt. */
  | { readonly type: "snap"; readonly word: string }
  /** Something typed at the command line again (a recent command). */
  | { readonly type: "type"; readonly text: string }
  | { readonly type: "deselect" }
  /** The selected objects brought into view in this half; the sides of the halves changed. */
  | { readonly type: "showIn"; readonly half: Half3d }
  | { readonly type: "swapSides" }
  | { readonly type: "focusProperties" }
  | { readonly type: "copyHistory" }
  | { readonly type: "file"; readonly action: "new" | "open" }
  | { readonly type: "doc"; readonly op: "save" | "saveAs" | "close"; readonly index: number }
  | { readonly type: "docs"; readonly op: "closeAll" | "closeOthers"; readonly index: number }
  | { readonly type: "layout"; readonly op: "new" | "rename" | "delete"; readonly name: string | null }
  | { readonly type: "layer"; readonly op: "new" | "delete" | "current"; readonly name: string }
  /** Every layer on and thawed, in one `layer.apply`. */
  | { readonly type: "showAllLayers" };

/** A label id (translated), a verbatim text (a keyword, a typed command, a name) or an object snap mode (translated). */
export type ItemLabel = { readonly id: LabelId } | { readonly text: string } | { readonly snapMode: string };

export interface ContextItem {
  readonly kind: "item";
  readonly key: string;
  readonly label: ItemLabel;
  readonly icon: IconName | undefined;
  readonly shortcut: string | undefined;
  readonly enabled: boolean;
  readonly action: ContextAction;
}

export interface ContextSubmenu {
  readonly kind: "submenu";
  readonly key: string;
  readonly label: ItemLabel;
  readonly enabled: boolean;
  readonly entries: readonly ContextEntry[];
}

export interface ContextSeparator {
  readonly kind: "separator";
  readonly key: string;
}

export type ContextEntry = ContextItem | ContextSubmenu | ContextSeparator;

/** What the menus depend on: a plain copy of the parts of the engine's mirror they read. */
export interface MenuSnapshot {
  readonly ready: boolean;
  readonly hasDoc: boolean;
  readonly commands: readonly CommandInfo[];
  readonly selection: number;
  readonly running: string | null;
  readonly prompt: Prompt | null;
  readonly recall: readonly string[];
  readonly docs: readonly DocSummary[];
  readonly activeDoc: number | null;
  readonly layouts: readonly LayoutInfo[];
  readonly layers: readonly LayerInfo[];
  readonly currentLayer: string;
}

const SEP = (key: string): ContextSeparator => ({ kind: "separator", key });

class Builder {
  readonly #byId: ReadonlyMap<string, CommandInfo>;
  readonly #snapshot: MenuSnapshot;

  constructor(snapshot: MenuSnapshot) {
    this.#snapshot = snapshot;
    this.#byId = new Map(snapshot.commands.map((c) => [c.id, c] as const));
  }

  /** An item that runs a registry command; disabled when the engine says so or does not know it. */
  command(id: string, label: LabelId, overrides: { icon?: IconName } = {}): ContextItem {
    const info = this.#byId.get(id);
    return {
      kind: "item",
      key: `cmd:${id}`,
      label: { id: label },
      icon: overrides.icon ?? iconOf(id),
      shortcut: shortcutText(info),
      enabled: this.#snapshot.ready && info?.enabled === true,
      action: { type: "command", id, interactive: info?.interactive === true },
    };
  }

  /** A command run at once on the selected objects (its JSON form), not one that asks to pick them. */
  onSelection(id: string, label: LabelId): ContextItem {
    return { ...this.command(id, label), action: { type: "command", id, interactive: false } };
  }

  item(
    key: string,
    label: ItemLabel,
    action: ContextAction,
    options: { enabled?: boolean; icon?: IconName | undefined; shortcut?: string | undefined } = {},
  ): ContextItem {
    return {
      kind: "item",
      key,
      label,
      icon: options.icon,
      shortcut: options.shortcut,
      enabled: options.enabled ?? this.#snapshot.ready,
      action,
    };
  }

  submenu(key: string, label: LabelId, entries: readonly ContextEntry[]): ContextSubmenu {
    return {
      kind: "submenu",
      key,
      label: { id: label },
      enabled: entries.some((e) => e.kind !== "separator" && e.enabled),
      entries,
    };
  }
}

/** The typed inputs that are commands (an id or an alias), newest first, each once. */
export function recentCommands(
  recall: readonly string[],
  commands: readonly CommandInfo[],
  limit = 8,
): string[] {
  const known = new Set<string>();
  for (const c of commands) {
    known.add(c.id.toLowerCase());
    for (const alias of c.aliases) known.add(alias.toLowerCase());
  }
  const seen = new Set<string>();
  const out: string[] = [];
  for (let i = recall.length - 1; i >= 0 && out.length < limit; i -= 1) {
    const text = (recall[i] ?? "").trim();
    const key = text.toLowerCase();
    if (text === "" || !known.has(key) || seen.has(key)) continue;
    seen.add(key);
    out.push(text);
  }
  return out;
}

function clipboard(b: Builder): ContextSubmenu {
  return b.submenu("clipboard", "clipboard", [
    b.command("cutclip", "cut"),
    b.command("copyclip", "copy"),
    b.command("copybase", "copyBase"),
    b.command("pasteclip", "paste"),
    b.command("pasteblock", "pasteBlock"),
    b.command("pasteorig", "pasteOriginal"),
  ]);
}

function idleCanvas(b: Builder, s: MenuSnapshot): ContextEntry[] {
  const recent = recentCommands(s.recall, s.commands);
  return [
    b.item(
      "repeat",
      { id: "repeat" },
      { type: "enter" },
      { enabled: s.ready && s.hasDoc && s.recall.length > 0, icon: "redo" },
    ),
    b.submenu(
      "recent",
      "recentInput",
      recent.map((text) => b.item(`recent:${text}`, { text: text.toUpperCase() }, { type: "type", text })),
    ),
    SEP("s1"),
    clipboard(b),
    b.submenu("isolate", "isolate", [
      b.command("isolateobjects", "isolateObjects"),
      b.command("hideobjects", "hideObjects"),
      b.command("unisolateobjects", "endIsolation"),
    ]),
    SEP("s2"),
    b.command("u", "undo"),
    b.command("redo", "redo"),
    SEP("s3"),
    b.command("pan", "pan"),
    b.command("zoom", "zoom"),
    SEP("s4"),
    b.command("qselect", "quickSelect"),
    b.command("find", "find"),
    b.item("options", { id: "options" }, { type: "dialog", request: { kind: "options" } }),
  ];
}

function selectionCanvas(b: Builder, s: MenuSnapshot): ContextEntry[] {
  return [
    b.command("erase", "erase"),
    b.command("move", "move"),
    b.command("copy", "copySelection"),
    b.command("scale", "scale"),
    b.command("rotate", "rotate"),
    SEP("s1"),
    b.submenu("draworder", "drawOrder", [
      b.command("draworder.front", "bringToFront"),
      b.command("draworder.back", "sendToBack"),
      b.command("draworder.above", "bringAbove"),
      b.command("draworder.under", "sendUnder"),
    ]),
    clipboard(b),
    b.submenu("layers", "layers", [
      b.onSelection("layoff", "hideLayers"),
      b.onSelection("layiso", "onlyLayers"),
      b.item(
        "showAllLayers",
        { id: "showAllLayers" },
        { type: "showAllLayers" },
        { enabled: s.ready && s.layers.some((layer) => !layer.on || layer.frozen) },
      ),
    ]),
    SEP("s2"),
    b.item("deselect", { id: "deselectAll" }, { type: "deselect" }),
    b.item("properties", { id: "properties" }, { type: "focusProperties" }),
    b.command("qpmode", "quickProperties"),
  ];
}

/** What there is to do with the other view, with both on the canvas. */
function halves(b: Builder, s: MenuSnapshot, half: Half3d | undefined): ContextEntry[] {
  if (half === undefined) return [];
  const other = half === "plan" ? "model" : "plan";
  const show = b.item(
    "showIn",
    { id: other === "model" ? "showIn3d" : "showInPlan" },
    { type: "showIn", half: other },
    { icon: other === "model" ? "cube" : "view-2d" },
  );
  return [
    SEP("halves"),
    ...(s.selection > 0 ? [show] : []),
    b.item("swapSides", { id: "swapSides" }, { type: "swapSides" }, { icon: "swap-sides" }),
  ];
}

function runningCanvas(b: Builder, s: MenuSnapshot): ContextEntry[] {
  const keywords = s.prompt?.keywords ?? [];
  const canPoint = s.prompt?.accept.point === true;
  return [
    b.item("enter", { id: "enter" }, { type: "enter" }, { shortcut: "Enter" }),
    b.item("cancel", { id: "cancel" }, { type: "cancel" }, { shortcut: "Esc" }),
    ...(keywords.length > 0
      ? [
          SEP("s1"),
          ...keywords.map((keyword) =>
            b.item(`kw:${keyword}`, { text: keyword }, { type: "keyword", keyword }),
          ),
        ]
      : []),
    SEP("s2"),
    {
      ...b.submenu("snap", "snapOverrides", [
        ...SNAP_MODES.map((mode) =>
          b.item(
            `snap:${mode.id}`,
            { snapMode: mode.id },
            { type: "snap", word: mode.word },
            { enabled: canPoint },
          ),
        ),
        SEP("snap-s"),
        b.item(
          "snap:none",
          { id: "snapNone" },
          { type: "snap", word: SNAP_NONE_WORD },
          { enabled: canPoint },
        ),
      ]),
      enabled: canPoint,
    },
    SEP("s3"),
    b.command("pan", "pan"),
    b.command("zoom", "zoom"),
  ];
}

function commandLine(b: Builder, s: MenuSnapshot): ContextEntry[] {
  const recent = recentCommands(s.recall, s.commands, 10);
  return [
    b.submenu(
      "recentCommands",
      "recentCommands",
      recent.map((text) => b.item(`recent:${text}`, { text: text.toUpperCase() }, { type: "type", text })),
    ),
    b.item("copyHistory", { id: "copyHistory" }, { type: "copyHistory" }, { enabled: true }),
    SEP("s1"),
    b.item("options", { id: "options" }, { type: "dialog", request: { kind: "options" } }, { enabled: true }),
  ];
}

function fileTab(b: Builder, s: MenuSnapshot, index: number): ContextEntry[] {
  const others = s.docs.some((d) => d.index !== index);
  return [
    b.item("new", { id: "newDrawing" }, { type: "file", action: "new" }, { icon: "new", shortcut: "Alt+N" }),
    b.item("open", { id: "open" }, { type: "file", action: "open" }, { icon: "open", shortcut: "Ctrl+O" }),
    SEP("s1"),
    b.item("save", { id: "save" }, { type: "doc", op: "save", index }, { icon: "save", shortcut: "Ctrl+S" }),
    b.item(
      "saveAs",
      { id: "saveAs" },
      { type: "doc", op: "saveAs", index },
      { icon: "save-as", shortcut: "Ctrl+Shift+S" },
    ),
    SEP("s2"),
    b.item("close", { id: "close" }, { type: "doc", op: "close", index }, { icon: "close" }),
    b.item("closeAll", { id: "closeAll" }, { type: "docs", op: "closeAll", index }),
    b.item(
      "closeOthers",
      { id: "closeOthers" },
      { type: "docs", op: "closeOthers", index },
      { enabled: s.ready && others },
    ),
  ];
}

const MODEL = "Model";

function layoutTab(b: Builder, s: MenuSnapshot, name: string | null): ContextEntry[] {
  const isLayout = name !== null && name.toLowerCase() !== MODEL.toLowerCase();
  const paperLayouts = s.layouts.filter((l) => l.name.toLowerCase() !== MODEL.toLowerCase()).length;
  return [
    b.item(
      "newLayout",
      { id: "newLayout" },
      { type: "layout", op: "new", name: null },
      { enabled: s.ready && s.hasDoc },
    ),
    b.item(
      "renameLayout",
      { id: "renameLayout" },
      { type: "layout", op: "rename", name },
      { enabled: s.ready && s.hasDoc && isLayout },
    ),
    b.item(
      "deleteLayout",
      { id: "deleteLayout" },
      { type: "layout", op: "delete", name },
      { enabled: s.ready && s.hasDoc && isLayout && paperLayouts > 1 },
    ),
    SEP("s1"),
    b.command("pagesetup", "pageSetup"),
  ];
}

function layersPalette(b: Builder, s: MenuSnapshot, name: string | null): ContextEntry[] {
  const layer = name === null ? undefined : s.layers.find((l) => l.name === name);
  const onLayer = s.ready && s.hasDoc && layer !== undefined;
  // `layiso` isolates the layers of the selected objects.
  const layiso = b.command("layiso", "isolateLayer");
  const isolate = { ...layiso, enabled: layiso.enabled && s.selection > 0 };
  return [
    b.item(
      "newLayer",
      { id: "newLayer" },
      { type: "layer", op: "new", name: nextLayerName(s.layers.map((l) => l.name)) },
      { enabled: s.ready && s.hasDoc },
    ),
    b.item(
      "deleteLayer",
      { id: "deleteLayer" },
      { type: "layer", op: "delete", name: name ?? "" },
      { enabled: onLayer && layer.name !== s.currentLayer && layer.name !== "0" },
    ),
    b.item(
      "setCurrent",
      { id: "setCurrent" },
      { type: "layer", op: "current", name: name ?? "" },
      { enabled: onLayer && layer.name !== s.currentLayer, icon: "make-current" },
    ),
    SEP("s1"),
    // Isolating works on the layers of the selected objects (`layiso` takes objects).
    isolate,
    b.command("layuniso", "endLayerIsolation"),
    b.command("layon", "turnAllLayersOn"),
    SEP("s2"),
    b.item(
      "manager",
      { id: "layerManager" },
      { type: "dialog", request: { kind: "layerManager" } },
      { enabled: s.ready && s.hasDoc, icon: iconOf("layer") },
    ),
  ];
}

function propertiesPalette(b: Builder): ContextEntry[] {
  return [b.command("qselect", "quickSelect"), b.command("qpmode", "quickProperties")];
}

/** The shortcut menu for a place of the workbench, from the engine's mirror. Pure: same inputs, same menu. */
export function buildContextMenu(target: ContextTarget, s: MenuSnapshot): ContextEntry[] {
  const b = new Builder(s);
  switch (target.kind) {
    case "canvas":
      if (s.running !== null) return runningCanvas(b, s);
      return [...(s.selection > 0 ? selectionCanvas(b, s) : idleCanvas(b, s)), ...halves(b, s, target.half)];
    case "commandLine":
      return commandLine(b, s);
    case "fileTab":
      return fileTab(b, s, target.index);
    case "layoutTab":
      return layoutTab(b, s, target.name);
    case "layers":
      return layersPalette(b, s, target.name);
    case "properties":
      return propertiesPalette(b);
  }
}

/** Every command id the menus can run (for tests that check them against the registry). */
export function commandIds(entries: readonly ContextEntry[]): string[] {
  const ids: string[] = [];
  for (const entry of entries) {
    if (entry.kind === "submenu") ids.push(...commandIds(entry.entries));
    else if (entry.kind === "item" && entry.action.type === "command") ids.push(entry.action.id);
  }
  return ids;
}
