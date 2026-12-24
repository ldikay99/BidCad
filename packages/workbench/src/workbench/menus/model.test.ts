import { describe, expect, it } from "vitest";
import { command, doc, MENU_COMMANDS } from "../../../test/engine.ts";
import { type LayoutNode, MENU_LAYOUT, MENU_NAMES } from "./layout.ts";
import {
  buildMenus,
  iconOf,
  type MenuContext,
  type MenuEntryModel,
  type MenuItemModel,
  type MenuModel,
  menuLabel,
  reachableIds,
  type SubmenuModel,
  startsInteractively,
} from "./model.ts";

const READY: MenuContext = {
  ready: true,
  hasDoc: true,
  docs: [doc(0, "Plan.dxf"), doc(1, "Site.dxf")],
  activeDoc: 1,
};

function menu(menus: readonly MenuModel[], name: string): MenuModel {
  const found = menus.find((m) => m.name === name);
  if (found === undefined) throw new Error(`no menu ${name}`);
  return found;
}

function labels(entries: readonly MenuEntryModel[]): string[] {
  return entries.map((e) => (e.kind === "separator" ? "-" : e.label));
}

function sub(entries: readonly MenuEntryModel[], label: string): SubmenuModel {
  const found = entries.find((e): e is SubmenuModel => e.kind === "submenu" && e.label === label);
  if (found === undefined) throw new Error(`no submenu ${label}`);
  return found;
}

function item(entries: readonly MenuEntryModel[], id: string): MenuItemModel {
  for (const e of entries) {
    if (e.kind === "item" && e.id === id) return e;
    if (e.kind === "submenu") {
      try {
        return item(e.entries, id);
      } catch {
        // Not in this submenu.
      }
    }
  }
  throw new Error(`no item ${id}`);
}

describe("the layout", () => {
  it("places nothing twice in one menu", () => {
    const names = (nodes: readonly LayoutNode[]): string[] =>
      nodes
        .filter((n) => n !== "-")
        .map((n) => JSON.stringify(typeof n === "object" && "sub" in n ? n.sub : n));
    const twice = MENU_NAMES.flatMap((name) => {
      const all = names(MENU_LAYOUT[name]);
      return all.filter((n, at) => all.indexOf(n) !== at).map((n) => `${name} > ${n}`);
    });
    expect(twice).toEqual([]);
  });
});

describe("buildMenus", () => {
  const menus = buildMenus(MENU_COMMANDS, READY);

  it("makes the 12 menus in the order of the layout", () => {
    expect(menus.map((m) => m.name)).toEqual([...MENU_NAMES]);
    expect(MENU_NAMES).toHaveLength(12);
  });

  it("places commands in the order, with the separators, of the curated layout", () => {
    expect(labels(menu(menus, "Edit").entries)).toEqual(["Undo", "Redo", "-", "Clear", "-", "Select All"]);
    expect(labels(menu(menus, "File").entries)).toEqual([
      "New Drawing",
      "New Drawing...",
      "New Drawing (Metric)",
      "New Drawing (Imperial)",
      "Open…",
      "-",
      "Save",
      "Save As…",
      "-",
      "Import PDF…",
    ]);
  });

  it("nests submenus as the layout says and labels items by their menu path leaf", () => {
    const draw = menu(menus, "Draw").entries;
    expect(labels(draw).slice(0, 4)).toEqual(["Line", "-", "Arc", "Circle"]);
    const circle = sub(draw, "Circle");
    expect(labels(circle.entries)).toEqual(["Center, Radius", "2 Points"]);
    expect(item(circle.entries, "circle")).toMatchObject({ label: "Center, Radius", icon: "circle" });
    expect(labels(sub(draw, "Arc").entries)).toEqual(["3 Points", "Center, Start, Angle"]);
  });

  it("builds a submenu from the registry's own paths when the layout says `from`", () => {
    const tools = menu(menus, "Tools").entries;
    expect(labels(sub(tools, "Inquiry").entries)).toEqual(["Distance", "Area"]);
    const parametric = sub(tools, "Parametric");
    expect(labels(sub(parametric.entries, "Geometric Constraints").entries)).toEqual(["Fix"]);
  });

  it("shows the shortcut as the keyboard has it (Cmd is Ctrl) and the icon of the command", () => {
    const edit = menu(menus, "Edit").entries;
    expect(item(edit, "redo")).toMatchObject({ shortcut: "Ctrl+Shift+Z", icon: "redo" });
    expect(item(menu(menus, "File").entries, "save")).toMatchObject({ shortcut: "Ctrl+S", icon: "save" });
  });

  it("carries the engine's disabled state and reason, and never re-derives them", () => {
    const edit = menu(menus, "Edit").entries;
    expect(item(edit, "u")).toMatchObject({ enabled: false, reason: "nothing to undo" });
    expect(item(edit, "erase.selection")).toMatchObject({ enabled: false, reason: "nothing selected" });
    expect(item(edit, "redo")).toMatchObject({ enabled: true, reason: null });
  });

  it("disables the file actions that need a drawing, with a reason, when none is open", () => {
    const none = buildMenus(MENU_COMMANDS, { ...READY, hasDoc: false, docs: [], activeDoc: null });
    const file = menu(none, "File").entries;
    expect(item(file, "save")).toMatchObject({ enabled: false, reason: "No drawing is open." });
    expect(item(file, "open")).toMatchObject({ enabled: true });
    const starting = buildMenus(MENU_COMMANDS, { ...READY, ready: false });
    expect(item(menu(starting, "File").entries, "open").enabled).toBe(false);
  });

  it("shows browser-safe shortcuts: Alt+N for New, never Ctrl+N or Ctrl+W (QA1-020)", () => {
    const registry = [
      ...MENU_COMMANDS,
      command("close", "Close", { menu: ["File", "Close"], shortcut: "Alt+W", interactive: false }),
    ];
    const file = menu(buildMenus(registry, READY), "File").entries;
    expect(item(file, "new").shortcut).toBe("Alt+N");
    expect(item(file, "new-metric").shortcut).toBeUndefined();
    expect(item(file, "close").shortcut).toBe("Alt+W");
    const shown = JSON.stringify(buildMenus(registry, READY));
    expect(shown).not.toContain("Ctrl+N");
    expect(shown).not.toContain("Ctrl+W");
  });

  it("never shows a browser-reserved chord, even if a registry named one", () => {
    const registry = [
      ...MENU_COMMANDS,
      command("close", "Close", { menu: ["File", "Close"], shortcut: "Cmd+W", interactive: false }),
    ];
    const file = menu(buildMenus(registry, READY), "File").entries;
    expect(item(file, "close").shortcut).toBeUndefined();
  });

  it("has no Recent Files submenu where files are not local (no list given)", () => {
    expect(labels(menu(menus, "File").entries)).not.toContain("Recent Files");
  });

  it("lists the recent files in File > Recent Files, newest first, then Clear Recent Files", () => {
    const recent = [
      { id: "r2", name: "Site.dxf", openedAt: 2, savedAt: null, handle: true },
      { id: "r1", name: "Plan.dxf", openedAt: 1, savedAt: 5, handle: false },
    ];
    const file = menu(buildMenus(MENU_COMMANDS, { ...READY, recent }), "File").entries;
    expect(labels(file).slice(0, 6)).toEqual([
      "New Drawing",
      "New Drawing...",
      "New Drawing (Metric)",
      "New Drawing (Imperial)",
      "Open…",
      "Recent Files",
    ]);
    const submenu = sub(file, "Recent Files");
    expect(labels(submenu.entries)).toEqual(["Site.dxf", "Plan.dxf", "-", "Clear Recent Files"]);
    expect(item(submenu.entries, "recent:r2")).toMatchObject({
      verbatim: true,
      enabled: true,
      run: { type: "recent", id: "r2" },
    });
    expect(item(submenu.entries, "recent:clear")).toMatchObject({
      enabled: true,
      run: { type: "clearRecent" },
    });
  });

  it("says there are no recent files, with nothing to clear", () => {
    const file = menu(buildMenus(MENU_COMMANDS, { ...READY, recent: [] }), "File").entries;
    const submenu = sub(file, "Recent Files");
    expect(labels(submenu.entries)).toEqual(["No recent files", "-", "Clear Recent Files"]);
    expect(item(submenu.entries, "recent:none").enabled).toBe(false);
    expect(item(submenu.entries, "recent:clear").enabled).toBe(false);
  });

  it("puts the Help commands in the Help menu: reference, shortcuts, About", () => {
    const registry = [
      ...MENU_COMMANDS,
      command("help.commands", "Command Reference", {
        menu: ["Help", "Command Reference"],
        interactive: false,
      }),
      command("help.shortcuts", "Keyboard Shortcuts", {
        menu: ["Help", "Keyboard Shortcuts"],
        interactive: false,
      }),
      command("help.about", "About BidCad", { menu: ["Help", "About BidCad"], interactive: false }),
    ];
    const help = menu(buildMenus(registry, READY), "Help").entries;
    expect(labels(help)).toEqual([
      "Getting Started",
      "-",
      "Command Reference",
      "Keyboard Shortcuts",
      "-",
      "About BidCad",
    ]);
    // Getting Started is the workbench's own item (the tour and the samples), not an engine command.
    expect(item(help, "guide:gettingStarted")).toMatchObject({ run: { type: "guide" }, enabled: true });
    // The reference answers to F1, which the keymap binds even though the registry gives it no shortcut.
    expect(item(help, "help.commands").shortcut).toBe("F1");
    expect(item(help, "help.about").run).toEqual({ type: "command", id: "help.about", interactive: false });
  });

  it("runs interactive commands with cmd.start, the others (and function-key toggles) at once", () => {
    const run = (id: string) => item(menu(menus, "Edit").entries, id).run;
    expect(run("redo")).toEqual({ type: "command", id: "redo", interactive: false });
    const circle = item(sub(menu(menus, "Draw").entries, "Circle").entries, "circle");
    expect(circle.run).toEqual({ type: "command", id: "circle", interactive: true });
    const ortho = MENU_COMMANDS.find((c) => c.id === "ortho");
    expect(ortho && startsInteractively(ortho)).toBe(false);
  });

  it("lists the open drawings in the Window menu and marks the active one", () => {
    const window = menu(menus, "Window").entries;
    expect(window.filter((e) => e.kind === "item").map((e) => e.label)).toEqual(["Plan.dxf", "Site.dxf"]);
    expect(item(window, "doc:1")).toMatchObject({ current: true, run: { type: "drawing", index: 1 } });
    expect(item(window, "doc:0").current).toBe(false);
  });

  it("puts commands the layout does not place under More, nested as their path says", () => {
    const modify = menu(menus, "Modify").entries;
    const more = sub(modify, "More");
    expect(labels(more.entries)).toEqual(["Frobnicate"]);
    expect(modify).toHaveLength(1);
    // After placed items, More follows a separator.
    const curl = { ...MENU_COMMANDS[0], id: "curl", label: "Curl", menu: ["Draw", "Curl"] } as never;
    const draw = menu(buildMenus([...MENU_COMMANDS, curl], READY), "Draw").entries;
    expect(draw[draw.length - 1]).toMatchObject({ kind: "submenu", label: "More" });
    expect(draw[draw.length - 2]?.kind).toBe("separator");
  });

  it("sends commands of a menu the bar does not have to Tools > More", () => {
    const more = sub(menu(menus, "Tools").entries, "More");
    const gadgets = sub(more.entries, "Gadgets");
    expect(labels(sub(gadgets.entries, "Deep").entries)).toEqual(["Zork"]);
  });

  it("reaches every command the registry puts in a menu, and none the registry keeps out", () => {
    const reachable = reachableIds(menus);
    for (const c of MENU_COMMANDS) {
      if (c.menu.length > 0) expect(reachable, c.id).toContain(c.id);
    }
    expect(reachable).not.toContain("hidden.helper");
  });

  it("drops layout ids the registry does not know and the menus that end up empty", () => {
    const small = buildMenus(
      MENU_COMMANDS.filter((c) => c.id === "line"),
      READY,
    );
    expect(labels(menu(small, "Draw").entries)).toEqual(["Line"]);
    expect(menu(small, "Modify").entries).toEqual([]);
    // Only the workbench's own Getting Started stays in Help when the registry has no Help commands.
    expect(labels(menu(small, "Help").entries)).toEqual(["Getting Started"]);
  });

  it("has unique keys inside a menu bar (React keys)", () => {
    const keys: string[] = [];
    const walk = (entries: readonly MenuEntryModel[]) => {
      for (const e of entries) {
        keys.push(e.key);
        if (e.kind === "submenu") walk(e.entries);
      }
    };
    for (const m of menus) walk(m.entries);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it("is a pure function of its inputs", () => {
    expect(buildMenus(MENU_COMMANDS, READY)).toEqual(buildMenus(MENU_COMMANDS, READY));
  });
});

describe("menu layout", () => {
  it("has the 11 menus a desktop drafter expects", () => {
    expect(Object.keys(MENU_LAYOUT)).toEqual([...MENU_NAMES]);
  });

  it("starts no menu or submenu with a separator and puts none twice in a row", () => {
    const check = (nodes: readonly unknown[], where: string) => {
      expect(nodes[0], where).not.toBe("-");
      expect(nodes[nodes.length - 1], where).not.toBe("-");
      nodes.forEach((n, i) => {
        if (n === "-") expect(nodes[i - 1], where).not.toBe("-");
        if (typeof n === "object" && n !== null && "items" in n && "sub" in n)
          check(n.items as unknown[], `${where}>${String(n.sub)}`);
      });
    };
    for (const name of MENU_NAMES) check(MENU_LAYOUT[name], name);
  });
});

describe("iconOf and menuLabel", () => {
  it("uses the command's own icon, then its parent's, and overrides the clipboard copy", () => {
    expect(iconOf("line")).toBe("line");
    expect(iconOf("circle.2p")).toBe("circle");
    expect(iconOf("erase.selection")).toBe("erase");
    expect(iconOf("copy")).toBe("copy-object");
    expect(iconOf("copyclip")).toBe("copy");
    expect(iconOf("no-such-command")).toBeUndefined();
  });

  it("labels a command by its path's last element, or its own label when the path is short", () => {
    const circle = MENU_COMMANDS.find((c) => c.id === "circle");
    const line = MENU_COMMANDS.find((c) => c.id === "line");
    expect(circle && menuLabel(circle)).toBe("Center, Radius");
    expect(line && menuLabel(line)).toBe("Line");
    expect(menuLabel({ ...MENU_COMMANDS[0], menu: ["File"], label: "Whole" } as never)).toBe("Whole");
  });
});
