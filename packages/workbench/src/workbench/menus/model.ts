import type { CommandInfo, DocSummary } from "@bidcad/engine-client";
import { type IconName, iconNameFor } from "@bidcad/ui-kit";
import type { RecentEntry } from "../../recent/model.ts";
import type { RegionKey, Regions } from "../../state/ui.ts";
import { normalizeChord, RESERVED_CHORDS } from "../shortcuts/keymap.ts";
import { type FileActionName, type LayoutNode, MENU_LAYOUT, MENU_NAMES, type MenuName } from "./layout.ts";

/** What selecting an item does. */
export type MenuRun =
  /** `cmd.start(id)` when `interactive`, else the command's JSON form (`cmd.execute(id, {})`). */
  | { readonly type: "command"; readonly id: string; readonly interactive: boolean }
  | { readonly type: "file"; readonly action: FileActionName }
  /** Opens a dialog of the workbench itself. */
  | { readonly type: "dialog"; readonly kind: "shortcuts" | "newDrawing" }
  | { readonly type: "drawing"; readonly index: number }
  /** Opens or closes a part of the workbench, or changes how it shows. */
  | { readonly type: "panels"; readonly item: PanelsItem }
  /** Opens Help > Getting Started (the tour and the samples). */
  | { readonly type: "guide" }
  /** Opens a file of the recent list. */
  | { readonly type: "recent"; readonly id: string }
  /** Empties the recent list. */
  | { readonly type: "clearRecent" };

export type PanelsItem = RegionKey | "toolsNarrow" | "onlyDrawing" | "showAll";

/** What the Panels submenu shows: what is open now, and which regions this screen size has. */
export interface PanelsContext {
  readonly regions: Regions;
  readonly toolsNarrow: boolean;
  readonly onlyDrawing: boolean;
  /** `full`: the tool sets have their wide form; `rail`: icons only; `null`: they open from a button. */
  readonly tools: "full" | "rail" | null;
  /** The palettes are docked (not in a drawer). */
  readonly dock: boolean;
  /** The command line has room for its history lines. */
  readonly history: boolean;
  /** The keys of "Only the drawing". */
  readonly chord: string | undefined;
}

export interface MenuItemModel {
  readonly kind: "item";
  /** Unique within the menu bar; stable across rebuilds. */
  readonly key: string;
  /** The command id (or the file action) the item stands for. */
  readonly id: string;
  /** English source text (translated when shown); `verbatim` labels (drawing titles) are not. */
  readonly label: string;
  readonly verbatim: boolean;
  readonly icon: IconName | undefined;
  /** Display form of the shortcut (`Ctrl+Shift+Z`). */
  readonly shortcut: string | undefined;
  readonly enabled: boolean;
  /** Why it is disabled, as the engine words it. */
  readonly reason: string | null;
  /** The active drawing in the Window menu. */
  readonly current: boolean;
  /** For an item that switches something: whether it is on. */
  readonly checked?: boolean;
  readonly run: MenuRun;
}

export interface MenuSeparatorModel {
  readonly kind: "separator";
  readonly key: string;
}

export interface SubmenuModel {
  readonly kind: "submenu";
  readonly key: string;
  readonly label: string;
  readonly entries: readonly MenuEntryModel[];
}

export type MenuEntryModel = MenuItemModel | MenuSeparatorModel | SubmenuModel;

export interface MenuModel {
  readonly name: MenuName;
  readonly entries: readonly MenuEntryModel[];
}

/** What the menus depend on besides the registry. */
export interface MenuContext {
  /** The engine is up: file actions can run. */
  readonly ready: boolean;
  /** A drawing is open. */
  readonly hasDoc: boolean;
  readonly docs: readonly DocSummary[];
  readonly activeDoc: number | null;
  /** The recently used local files (newest first); absent where files are not local (no submenu). */
  readonly recent?: readonly RecentEntry[];
  /** Absent: no Panels submenu. */
  readonly panels?: PanelsContext;
}

/** The submenu that collects commands the layout does not place. */
export const MORE = "More";

/** Source text of the Recent Files submenu and its two fixed items (catalog keys, see `labels.ts`). */
export const RECENT_SUBMENU = "Recent Files";
export const NO_RECENT = "No recent files";
export const CLEAR_RECENT = "Clear Recent Files";

/** Which registry command stands behind each file action (its shortcut comes from it). */
const FILE_COMMAND: Readonly<Record<FileActionName, string>> = {
  new: "new",
  "new-metric": "new",
  "new-imperial": "new",
  open: "open",
  save: "qsave",
  "save-as": "saveas",
  "import-pdf": "pdf.import",
};

/** Source text of the file actions (the registry's labels are for the dialog forms). */
export const FILE_LABEL: Readonly<Record<FileActionName, string>> = {
  new: "New Drawing",
  "new-metric": "New Drawing (Metric)",
  "new-imperial": "New Drawing (Imperial)",
  open: "Open…",
  save: "Save",
  "save-as": "Save As…",
  "import-pdf": "Import PDF…",
};

/** Source text of the items that open the workbench's own dialogs. */
export const DIALOG_LABEL: Readonly<Record<"shortcuts" | "newDrawing", string>> = {
  shortcuts: "Keyboard Shortcuts...",
  newDrawing: "New Drawing...",
};

/** Source text of Help > Getting Started (a catalog key, see `labels.ts`). */
export const GUIDE_LABEL = "Getting Started";

export const FILE_ICON: Readonly<Record<FileActionName, IconName>> = {
  new: "new",
  "new-metric": "new",
  "new-imperial": "new",
  open: "open",
  save: "save",
  "save-as": "save-as",
  "import-pdf": "insert",
};

export const FILE_SHORTCUT: Readonly<Partial<Record<FileActionName, string>>> = {
  new: "Alt+N",
  open: "Ctrl+O",
  save: "Ctrl+S",
  "save-as": "Ctrl+Shift+S",
};

/** Built-in keys of commands the registry gives no shortcut (the keymap binds them; the menu shows them). */
const BUILT_IN_SHORTCUT: Readonly<Record<string, string>> = { "help.commands": "F1" };

/** Commands whose own id resolves to a clipboard or generic glyph but that mean something else here. */
const ICON_OVERRIDES: Readonly<Record<string, IconName>> = {
  copy: "copy-object",
  ncopy: "copy-object",
  "layer.current": "make-current",
  "pan.left": "pan",
  "pan.right": "pan",
  "pan.up": "pan",
  "pan.down": "pan",
};

/** The icon of a command: its own, else its parent's (`circle.2p` shows the circle), else none. */
export function iconOf(id: string): IconName | undefined {
  const override = ICON_OVERRIDES[id];
  if (override !== undefined) return override;
  const own = iconNameFor(id);
  if (own !== undefined) return own;
  const dot = id.indexOf(".");
  return dot > 0 ? iconNameFor(id.slice(0, dot)) : undefined;
}

/** `cmd.start` runs the interactive form; function-key toggles act at once (as at the keyboard). */
export function startsInteractively(info: CommandInfo): boolean {
  return info.interactive && !(info.shortcut !== null && /^F\d{1,2}$/.test(info.shortcut));
}

/** A registry shortcut (`Cmd+Shift+Z`) as shown (`Ctrl+Shift+Z`). */
export function shortcutText(info: CommandInfo | undefined, fallback?: string): string | undefined {
  // A chord the browser keeps (Ctrl+N, Ctrl+W) is never bound, so it is never shown either.
  if (info?.shortcut) {
    const chord = normalizeChord(info.shortcut);
    return RESERVED_CHORDS.has(chord) ? fallback : chord;
  }
  return fallback;
}

/** The label a registry command shows in a menu: the last element of its menu path, else its own label. */
export function menuLabel(info: CommandInfo): string {
  const leaf = info.menu.length >= 2 ? info.menu[info.menu.length - 1] : undefined;
  return leaf ?? info.label;
}

function commandItem(info: CommandInfo, key: string): MenuItemModel {
  return {
    kind: "item",
    key,
    id: info.id,
    label: menuLabel(info),
    verbatim: false,
    icon: iconOf(info.id),
    shortcut: shortcutText(info, BUILT_IN_SHORTCUT[info.id]),
    enabled: info.enabled,
    reason: info.enabled ? null : info.disabledReason,
    current: false,
    run: { type: "command", id: info.id, interactive: startsInteractively(info) },
  };
}

/** Removes leading, trailing and doubled separators, and submenus that ended up empty. */
function tidy(entries: readonly MenuEntryModel[]): MenuEntryModel[] {
  const kept: MenuEntryModel[] = [];
  for (const entry of entries) {
    if (entry.kind === "submenu") {
      const inner = tidy(entry.entries);
      if (inner.length > 0) kept.push({ ...entry, entries: inner });
    } else if (entry.kind === "separator") {
      if (kept.length > 0 && kept[kept.length - 1]?.kind !== "separator") kept.push(entry);
    } else {
      kept.push(entry);
    }
  }
  while (kept[kept.length - 1]?.kind === "separator") kept.pop();
  return kept;
}

/** A submenu while it is being filled. */
interface OpenSubmenu {
  kind: "submenu";
  key: string;
  label: string;
  entries: MenuEntryModel[];
}

/**
 * Nests commands by the part of their menu path after `skip` elements (`["Tools", "Inquiry", "QuickCalc"]`
 * with `skip` 2 is one item "QuickCalc"; deeper paths become submenus), in registry order.
 */
function nestByPath(
  commands: readonly CommandInfo[],
  skip: number,
  keyPrefix: string,
  placed: Set<string>,
): MenuEntryModel[] {
  const top: MenuEntryModel[] = [];
  const groups = new Map<string, OpenSubmenu>();
  for (const info of commands) {
    placed.add(info.id);
    let list = top;
    let path = keyPrefix;
    for (const group of info.menu.slice(skip, -1)) {
      path = `${path}/${group}`;
      let sub = groups.get(path);
      if (sub === undefined) {
        sub = { kind: "submenu", key: path, label: group, entries: [] };
        groups.set(path, sub);
        list.push(sub);
      }
      list = sub.entries;
    }
    list.push(commandItem(info, `${path}#${info.id}`));
  }
  return top;
}

function hasPrefix(info: CommandInfo, prefix: readonly string[]): boolean {
  return info.menu.length > prefix.length && prefix.every((part, i) => info.menu[i] === part);
}

/** An item of the Recent Files submenu that is not a file. */
function fixedItem(key: string, id: string, label: string, enabled: boolean): MenuItemModel {
  return {
    kind: "item",
    key,
    id,
    label,
    verbatim: false,
    icon: undefined,
    shortcut: undefined,
    enabled,
    reason: null,
    current: false,
    run: { type: "clearRecent" },
  };
}

/** File > Recent Files: the remembered files (or a disabled note), then Clear Recent Files. */
function recentSubmenu(key: string, recent: readonly RecentEntry[], ready: boolean): SubmenuModel {
  const files: MenuItemModel[] = recent.map((entry) => ({
    kind: "item",
    key: `${key}#${entry.id}`,
    id: `recent:${entry.id}`,
    label: entry.name,
    verbatim: true,
    icon: undefined,
    shortcut: undefined,
    enabled: ready,
    reason: null,
    current: false,
    run: { type: "recent", id: entry.id },
  }));
  const none = recent.length === 0;
  return {
    kind: "submenu",
    key,
    label: RECENT_SUBMENU,
    entries: [
      ...(none ? [fixedItem(`${key}#none`, "recent:none", NO_RECENT, false)] : files),
      { kind: "separator", key: `${key}-separator` },
      fixedItem(`${key}#clear`, "recent:clear", CLEAR_RECENT, !none),
    ],
  };
}

/** Source text of the Panels submenu (catalog keys, see `labels.ts`). */
export const PANELS_SUBMENU = "Panels";

/** View > Panels: only the regions this screen size has, each with a mark while it is open. */
function panelsSubmenu(key: string, panels: PanelsContext): SubmenuModel {
  const { regions } = panels;
  const item = (id: PanelsItem, label: string, checked?: boolean, shortcut?: string): MenuItemModel => ({
    kind: "item",
    key: `${key}#${id}`,
    id: `panels:${id}`,
    label,
    verbatim: false,
    icon: undefined,
    shortcut,
    enabled: true,
    reason: null,
    current: false,
    ...(checked === undefined ? {} : { checked }),
    run: { type: "panels", item: id },
  });
  const separator = (n: number): MenuSeparatorModel => ({ kind: "separator", key: `${key}-${n}` });
  const entries: MenuEntryModel[] = [];
  if (panels.tools !== null) entries.push(item("tools", "Tools", regions.tools));
  if (panels.tools === "full") {
    entries.push(item("toolsNarrow", "Tools as Icons Only", regions.tools && panels.toolsNarrow));
  }
  if (panels.dock) {
    entries.push(
      item("dock", "Palettes", regions.dock),
      item("layers", "Layers and Blocks", regions.dock && regions.layers),
      item("properties", "Properties", regions.dock && regions.properties),
    );
  }
  if (panels.history) entries.push(item("commandHistory", "Command History Lines", regions.commandHistory));
  entries.push(
    separator(1),
    item("view3dToolbar", "3D View Tools", regions.view3dToolbar),
    item("viewCube", "View Cube", regions.viewCube),
    item("navigation", "Navigation Buttons", regions.navigation),
    separator(2),
    item("onlyDrawing", "Only the Drawing", panels.onlyDrawing, panels.chord),
    item("showAll", "Show All Panels"),
  );
  return { kind: "submenu", key, label: PANELS_SUBMENU, entries };
}

/** Builds the 11 menus from the registry and the curated layout. Pure: the same inputs, the same menus. */
export function buildMenus(commands: readonly CommandInfo[], context: MenuContext): MenuModel[] {
  const byId = new Map(commands.map((c) => [c.id, c] as const));
  const placed = new Set<string>();

  const place = (n: LayoutNode, path: string, index: number): MenuEntryModel[] => {
    if (n === "-") return [{ kind: "separator", key: `${path}/${index}` }];
    if (typeof n === "string") {
      const info = byId.get(n);
      if (info === undefined) return [];
      placed.add(info.id);
      return [commandItem(info, `${path}#${info.id}`)];
    }
    if ("file" in n) {
      const info = byId.get(FILE_COMMAND[n.file]);
      if (info !== undefined) placed.add(info.id);
      const needsDoc = n.file === "save" || n.file === "save-as";
      const blocked = context.ready && needsDoc && !context.hasDoc;
      return [
        {
          kind: "item",
          key: `${path}#file:${n.file}`,
          id: n.file,
          label: FILE_LABEL[n.file],
          verbatim: false,
          icon: FILE_ICON[n.file],
          shortcut: shortcutText(n.file === "new" ? info : undefined, FILE_SHORTCUT[n.file]),
          enabled: context.ready && !blocked,
          reason: blocked ? "No drawing is open." : null,
          current: false,
          run: { type: "file", action: n.file },
        },
      ];
    }
    if ("dialog" in n) {
      return [
        {
          kind: "item",
          key: `${path}#dialog:${n.dialog}`,
          id: `dialog:${n.dialog}`,
          label: DIALOG_LABEL[n.dialog],
          verbatim: false,
          icon: undefined,
          shortcut: undefined,
          enabled: context.ready,
          reason: null,
          current: false,
          run: { type: "dialog", kind: n.dialog },
        },
      ];
    }
    if ("guide" in n) {
      return [
        {
          kind: "item",
          key: `${path}#guide:${n.guide}`,
          id: `guide:${n.guide}`,
          label: GUIDE_LABEL,
          verbatim: false,
          icon: undefined,
          shortcut: undefined,
          enabled: context.ready,
          reason: null,
          current: false,
          run: { type: "guide" },
        },
      ];
    }
    if ("panels" in n) {
      return context.panels === undefined ? [] : [panelsSubmenu(`${path}>${PANELS_SUBMENU}`, context.panels)];
    }
    if ("recent" in n) {
      if (context.recent === undefined) return [];
      return [recentSubmenu(`${path}>${RECENT_SUBMENU}`, context.recent, context.ready)];
    }
    if ("drawings" in n) {
      return context.docs.map((doc) => ({
        kind: "item" as const,
        key: `${path}#doc:${doc.uid}`,
        id: `doc:${doc.index}`,
        label: doc.title,
        verbatim: true,
        icon: undefined,
        shortcut: undefined,
        enabled: true,
        reason: null,
        current: doc.index === context.activeDoc,
        run: { type: "drawing" as const, index: doc.index },
      }));
    }
    const key = `${path}>${n.sub}`;
    if ("from" in n) {
      const members = commands.filter((c) => hasPrefix(c, n.from));
      return [
        { kind: "submenu", key, label: n.sub, entries: nestByPath(members, n.from.length, key, placed) },
      ];
    }
    return [
      { kind: "submenu", key, label: n.sub, entries: n.items.flatMap((child, i) => place(child, key, i)) },
    ];
  };

  const menus = MENU_NAMES.map((name) => ({
    name,
    entries: MENU_LAYOUT[name].flatMap((n, i) => place(n, name, i)),
  }));

  // Everything the registry puts in a menu but the layout did not place is still reachable, under More.
  const left = commands.filter((c) => c.menu.length > 0 && !placed.has(c.id));
  const known: readonly string[] = MENU_NAMES;
  const extra = new Map<MenuName, MenuEntryModel[]>();
  for (const name of MENU_NAMES) {
    const mine = left.filter((c) => c.menu[0] === name);
    if (mine.length > 0) extra.set(name, nestByPath(mine, 1, `${name}>${MORE}`, new Set()));
  }
  // A menu the bar does not have: its commands go to Tools > More, under the menu's own name.
  const strays = left.filter((c) => c.menu[0] !== undefined && !known.includes(c.menu[0]));
  for (const root of new Set(strays.map((c) => c.menu[0] ?? ""))) {
    const key = `Tools>${MORE}/${root}`;
    const members = strays.filter((c) => c.menu[0] === root);
    const group: SubmenuModel = {
      kind: "submenu",
      key,
      label: root,
      entries: nestByPath(members, 1, key, new Set()),
    };
    extra.set("Tools", [...(extra.get("Tools") ?? []), group]);
  }
  return menus.map((m) => {
    const more = extra.get(m.name);
    if (more === undefined) return { name: m.name, entries: tidy(m.entries) };
    const submenu: SubmenuModel = { kind: "submenu", key: `${m.name}>${MORE}`, label: MORE, entries: more };
    const separator: MenuSeparatorModel = { kind: "separator", key: `${m.name}>${MORE}-separator` };
    return { name: m.name, entries: tidy([...m.entries, separator, submenu]) };
  });
}

/** Every command id a menu item can run, for tests and diagnostics. */
export function reachableIds(menus: readonly MenuModel[]): Set<string> {
  const ids = new Set<string>();
  const walk = (entries: readonly MenuEntryModel[]) => {
    for (const entry of entries) {
      if (entry.kind === "submenu") walk(entry.entries);
      else if (entry.kind === "item" && entry.run.type === "command") ids.add(entry.run.id);
      else if (entry.kind === "item" && entry.run.type === "file") ids.add(FILE_COMMAND[entry.run.action]);
    }
  };
  for (const menu of menus) walk(menu.entries);
  return ids;
}
