import type { CommandInfo, DocSummary, Prompt, PromptState } from "@bidcad/engine-client";
import { createFakeEngine, type FakeEngine, type FakeEngineOptions } from "@bidcad/engine-client/testing";

/** A registry entry for tests. */
export function command(id: string, label: string, extra: Partial<CommandInfo> = {}): CommandInfo {
  return {
    id,
    label,
    menu: [],
    shortcut: null,
    aliases: [],
    params: "",
    interactive: true,
    enabled: true,
    disabledReason: null,
    ...extra,
  };
}

/** A small registry: enough for autocomplete and shortcut tests. */
export const COMMANDS: CommandInfo[] = [
  command("line", "Line", { aliases: ["l"] }),
  command("layer", "Layer Properties Manager", { aliases: ["la"] }),
  command("circle", "Circle", { aliases: ["c"] }),
  command("circle.2p", "Circle, 2 Points"),
  command("copy", "Copy", { aliases: ["co", "cp"] }),
  command("u", "Undo", { shortcut: "Cmd+Z", interactive: false }),
  command("redo", "Redo", { shortcut: "Cmd+Shift+Z", interactive: false }),
  command("selectall", "Select All", { shortcut: "Cmd+A", interactive: false }),
  command("erase.selection", "Clear", { shortcut: "Delete", interactive: false }),
  command("isoplane", "Isometric Plane", { shortcut: "F5" }),
  command("zoom", "Zoom", { aliases: ["z"] }),
];

/** A registry with menu paths, as the engine reports them (a small slice of the real one). */
export const MENU_COMMANDS: CommandInfo[] = [
  command("new", "New Drawing...", {
    menu: ["File", "New Drawing..."],
    shortcut: "Alt+N",
    interactive: false,
  }),
  command("open", "Open...", { menu: ["File", "Open..."], shortcut: "Cmd+O", interactive: false }),
  command("qsave", "Save", { menu: ["File", "Save"], shortcut: "Cmd+S", interactive: false }),
  command("saveas", "Save As...", {
    menu: ["File", "Save As..."],
    shortcut: "Cmd+Shift+S",
    interactive: false,
  }),
  command("u", "Undo", {
    menu: ["Edit", "Undo"],
    shortcut: "Cmd+Z",
    interactive: false,
    enabled: false,
    disabledReason: "nothing to undo",
  }),
  command("redo", "Redo", { menu: ["Edit", "Redo"], shortcut: "Cmd+Shift+Z", interactive: false }),
  command("selectall", "Select All", { menu: ["Edit", "Select All"], shortcut: "Cmd+A", interactive: false }),
  command("erase.selection", "Clear", {
    menu: ["Edit", "Clear"],
    shortcut: "Delete",
    interactive: false,
    enabled: false,
    disabledReason: "nothing selected",
  }),
  command("line", "Line", { menu: ["Draw", "Line"], aliases: ["l"] }),
  command("circle", "Circle", { menu: ["Draw", "Circle", "Center, Radius"], aliases: ["c"] }),
  command("circle.2p", "2 Points", { menu: ["Draw", "Circle", "2 Points"] }),
  command("arc", "Arc", { menu: ["Draw", "Arc", "3 Points"] }),
  command("arc.csa", "Center, Start, Angle", { menu: ["Draw", "Arc", "Center, Start, Angle"] }),
  command("zoom.extents", "Zoom Extents", { menu: ["View", "Zoom", "Extents"] }),
  command("ortho", "Ortho Mode", { menu: [], shortcut: "F8" }),
  command("layer", "Layers", { menu: ["Format", "Layers"] }),
  command("dist", "Distance", { menu: ["Tools", "Inquiry", "Distance"] }),
  command("area", "Area", { menu: ["Tools", "Inquiry", "Area"] }),
  command("gcfix", "Fix", { menu: ["Tools", "Parametric", "Geometric Constraints", "Fix"] }),
  // Not placed by the layout: they land in More.
  command("frobnicate", "Frobnicate", { menu: ["Modify", "Frobnicate"] }),
  command("zork", "Zork", { menu: ["Gadgets", "Deep", "Zork"] }),
  // Not in any menu by the engine's own choice (command line only).
  command("hidden.helper", "Hidden Helper", { menu: [] }),
];

export function doc(index: number, title: string, extra: Partial<DocSummary> = {}): DocSummary {
  return {
    index,
    uid: `doc-${index}`,
    title,
    path: null,
    dirty: false,
    revision: 1,
    layout: null,
    blockEditor: null,
    entities: 0,
    tables: { layers: 1, styles: 1, blocks: 1, layouts: 1 },
    ...extra,
  };
}

/** A structured prompt (the running command's) with the line the engine would show. */
export function prompt(
  command: string,
  message: string,
  options: { keywords?: string[]; text?: boolean; point?: boolean; default?: string } = {},
): PromptState {
  const keywords = options.keywords ?? [];
  const active: Prompt = {
    message,
    keywords,
    default: options.default ?? null,
    accept: {
      point: options.point ?? !options.text,
      number: false,
      text: options.text ?? false,
      select: false,
      enter: true,
    },
    base: null,
    deferred: false,
    corner: false,
    grip: null,
    picker: null,
    raw: false,
    distance: false,
    picksObjects: false,
  };
  const list = keywords.length > 0 ? ` or [${keywords.join("/")}]` : "";
  const def = options.default === undefined ? "" : ` <${options.default}>`;
  return { text: `${command} ${message}${list}${def}:`, active };
}

export const IDLE: PromptState = { text: "Command:", active: null };

/** A fake engine that starts like the real one: one empty drawing, idle at `Command:`. */
export function workbenchEngine(options: FakeEngineOptions = {}): FakeEngine {
  const engine = createFakeEngine({ commands: COMMANDS, ...options });
  engine.handle("engine.hello", () => ({
    delta: { prompt: IDLE, running: null, docs: [doc(0, "Drawing1.dwg")], activeDoc: 0, selection: [] },
  }));
  return engine;
}
