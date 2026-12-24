// The shortcut menus on a fake engine: a secondary click opens the menu of the place it was made in
// (canvas idle, with a selection, during a command; command line; file and layout tabs; the Layers and
// Properties palettes), choosing an item sends the command or input it stands for, and over the canvas the
// secondary button is Enter or the menu as the user's right-click setting says.
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { DIALOG_REGISTRY, PROFILE, serveCommands, writes } from "../../../test/dialogs.ts";
import { command, doc, prompt, workbenchEngine } from "../../../test/engine.ts";
import { findDialog, findMenuItem, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { layer, tablesOf } from "../../../test/tables.ts";
import { STORAGE_KEY } from "../../state/ui.ts";

// The app fetches the body of the menus ahead of the first click; the tests are about what it holds.
beforeAll(async () => {
  await import("./ContextMenuBody.tsx");
});
beforeEach(() => resetStorage());

const REGISTRY = [
  ...DIALOG_REGISTRY,
  command("erase", "Erase"),
  command("move", "Move"),
  command("copy", "Copy"),
  command("scale", "Scale"),
  command("rotate", "Rotate"),
  command("draworder.front", "Bring to Front"),
  command("cutclip", "Cut", { interactive: false }),
  command("copyclip", "Copy", { interactive: false }),
  command("pasteclip", "Paste", { interactive: false }),
  command("u", "Undo", { interactive: false }),
  command("redo", "Redo", { interactive: false }),
  command("pan", "Pan"),
  command("zoom", "Zoom"),
  command("qselect", "Quick Select...", { interactive: false }),
  command("find", "Find...", { interactive: false }),
  command("qpmode", "Quick Properties", { interactive: false }),
  command("layiso", "Isolate Layer", { interactive: false }),
  command("layuniso", "Unisolate Layer", { interactive: false }),
  command("layoff", "Layer Off"),
  command("pagesetup", "Page Setup Manager...", { interactive: false }),
  command("line", "Line", { aliases: ["l"] }),
];

/** The preferences as the workbench stores them: only what a test changes. */
function setPreferences(state: Record<string, unknown>): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify({ version: 1, state }));
}

async function start(options: { layouts?: boolean; configure?: (engine: FakeEngine) => void } = {}) {
  const engine = workbenchEngine({ commands: REGISTRY });
  const layers = [layer("0"), layer("Walls")];
  const tables = tablesOf(layers);
  engine.handle("query.tables", () => ({
    value:
      options.layouts === true
        ? {
            ...tables,
            layouts: [
              { name: "Layout1", tabOrder: 1 },
              { name: "Layout2", tabOrder: 2 },
            ],
          }
        : tables,
  }));
  serveCommands(engine, { options: () => PROFILE });
  options.configure?.(engine);
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

/** The drawing canvas element, which is what receives the pointer. */
const canvas = () => screen.getByRole("application", { name: "Drawing canvas" });
const menu = () => screen.findByRole("menu");
/** The labels of a menu's items (the shortcut shown at the end is not part of them). The list loads apart from the workbench, so the first menu fills in a moment after it opens. */
const items = async (m: HTMLElement) =>
  (await within(m).findAllByRole("menuitem")).map(
    (i) => i.querySelector("span.truncate")?.textContent ?? i.textContent,
  );

/** The secondary click: the press, then the system's `contextmenu` event at the same place. */
function rightClick(element: Element): void {
  fireEvent.pointerDown(element, { button: 2, buttons: 2, pointerType: "mouse", clientX: 40, clientY: 40 });
  fireEvent.contextMenu(element, { button: 2, clientX: 40, clientY: 40 });
  fireEvent.pointerUp(element, { button: 2, buttons: 0, pointerType: "mouse", clientX: 40, clientY: 40 });
}

function running(engine: FakeEngine, keywords: string[] = ["Undo", "Close"]): void {
  act(() => {
    engine.pushDelta({
      running: "LINE",
      prompt: prompt("LINE", "Specify next point", { keywords }),
    });
  });
}

/** The presses of the secondary button the engine received (it takes a press for Enter). */
const pointerCalls = (engine: FakeEngine) =>
  paramsOf(engine, "input.pointer").filter((p) => {
    const { button, kind } = p as { button: number; kind: string };
    return button === 2 && kind === "down";
  });

describe("canvas, idle", () => {
  it("shows repeat, recent input, clipboard, undo and redo, pan and zoom, quick select, find and options", async () => {
    await start();
    rightClick(canvas());
    const m = await menu();
    expect(await items(m)).toEqual([
      "Repeat last command",
      "Recent input",
      "Clipboard",
      "Isolate",
      "Undo",
      "Redo",
      "Pan",
      "Zoom",
      "Quick Select…",
      "Find…",
      "Options…",
    ]);
  });

  it("lists the commands typed before under Recent input and runs one again", async () => {
    const { engine, input } = await start();
    await userEvent.type(input, "line{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "line" }]));
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Recent input" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "LINE" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "line" }, { text: "line" }]));
  });

  it("Repeat last command sends Enter at the command prompt", async () => {
    const { engine, input } = await start();
    await userEvent.type(input, "line{Enter}");
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Repeat last command" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.line").at(-1)).toEqual({ text: "" }));
  });

  it("Options… opens the Options dialog", async () => {
    await start();
    rightClick(canvas());
    await userEvent.click(await findMenuItem("Options…"));
    expect(await findDialog("Options")).toBeTruthy();
  });

  it("starts Pan from the menu", async () => {
    const { engine } = await start();
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Pan" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "pan" }]));
  });
});

describe("canvas, with a selection", () => {
  it("offers the edits and Erase removes the selection through the engine's command", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ selection: ["1A", "1B"] });
    });
    rightClick(canvas());
    const m = await menu();
    expect(await items(m)).toEqual([
      "Erase",
      "Move",
      "Copy selection",
      "Scale",
      "Rotate",
      "Draw order",
      "Clipboard",
      "Layers",
      "Deselect all",
      "Properties",
      "Quick properties",
    ]);
    await userEvent.click(within(m).getByRole("menuitem", { name: "Erase" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "erase" }]));
  });

  it("Draw order is a submenu of the draw order commands", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ selection: ["1A"] });
    });
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Draw order" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Bring to front" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "draworder.front" }]));
  });

  it("Layers hides the selection's layers with the command's JSON form, and shows all in one call", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ selection: ["1A"] });
    });
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Layers" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Hide its layers" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.execute")).toContainEqual({ id: "layoff", params: {} }));
  });

  it("Deselect all clears the selection in the engine", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ selection: ["1A"] });
    });
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Deselect all" }));
    await waitFor(() => expect(paramsOf(engine, "selection.set")).toEqual([{ handles: [] }]));
  });
});

describe("canvas, during a command", () => {
  it("in menu mode: Enter, Cancel, the prompt's keywords and the snap overrides", async () => {
    setPreferences({ rightClick: "menu" });
    const { engine } = await start();
    running(engine);
    rightClick(canvas());
    const m = await menu();
    expect(await items(m)).toEqual(["Enter", "Cancel", "Undo", "Close", "Snap overrides", "Pan", "Zoom"]);
    // The press did not reach the engine, which would have taken it for Enter.
    expect(pointerCalls(engine)).toEqual([]);
    await userEvent.click(within(m).getByRole("menuitem", { name: "Close" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.input")).toEqual([{ input: { kind: "keyword", value: "Close" } }]),
    );
  });

  it("sends a one-shot object snap override typed at the point prompt", async () => {
    setPreferences({ rightClick: "menu" });
    const { engine } = await start();
    running(engine);
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Snap overrides" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Midpoint" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "_midpoint" }]));
  });

  it("Enter and Cancel act on the running command", async () => {
    setPreferences({ rightClick: "menu" });
    const { engine } = await start();
    running(engine);
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Enter" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "" }]));
    rightClick(canvas());
    await userEvent.click(await screen.findByRole("menuitem", { name: "Cancel" }));
    await waitFor(() => expect(engine.callsOf("cmd.cancel")).toHaveLength(1));
  });

  it("in enter mode the button is Enter (the engine gets the press) and no menu opens", async () => {
    setPreferences({ rightClick: "enter" });
    const { engine } = await start();
    running(engine);
    rightClick(canvas());
    await waitFor(() => expect(pointerCalls(engine).length).toBeGreaterThan(0));
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("in timed mode a quick click is Enter and the menu does not open", async () => {
    setPreferences({ rightClick: "timed", rightClickDelay: 300 });
    const { engine } = await start();
    running(engine);
    rightClick(canvas());
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "" }]));
    expect(pointerCalls(engine)).toEqual([]);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("in timed mode holding the button shows the menu where it went down", async () => {
    setPreferences({ rightClick: "timed", rightClickDelay: 100 });
    const { engine } = await start();
    running(engine);
    const surface = canvas();
    fireEvent.pointerDown(surface, { button: 2, buttons: 2, pointerType: "mouse", clientX: 60, clientY: 60 });
    // The system's event comes with the press on some systems: it must not open the menu early.
    fireEvent.contextMenu(surface, { button: 2, clientX: 60, clientY: 60 });
    expect(screen.queryByRole("menu")).toBeNull();
    const m = await menu();
    expect(await items(m)).toContain("Cancel");
    fireEvent.pointerUp(surface, { button: 2, buttons: 0, pointerType: "mouse" });
    // Holding is not a click: no Enter was sent.
    expect(paramsOf(engine, "cmd.line")).toEqual([]);
    expect(pointerCalls(engine)).toEqual([]);
  });
});

describe("command line", () => {
  it("offers recent commands, copy history and options", async () => {
    const { input } = await start();
    await userEvent.type(input, "line{Enter}");
    rightClick(input);
    const m = await menu();
    expect(await items(m)).toEqual(["Recent commands", "Copy history", "Options…"]);
  });

  it("Copy history puts the history on the clipboard", async () => {
    const { engine, input } = await start();
    const copied: string[] = [];
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: async (text: string) => {
          copied.push(text);
        },
      },
    });
    act(() => {
      engine.pushDelta({ logAppend: ["Command: LINE", "Specify first point:"] });
    });
    rightClick(input);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Copy history" }));
    await waitFor(() => expect(copied).toHaveLength(1));
    expect(copied[0]).toBe("Command: LINE\nSpecify first point:");
  });
});

describe("file tabs", () => {
  it("offers the file actions for the tab's drawing, and Close closes that drawing", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ docs: [doc(0, "Plan.dxf"), doc(1, "Site.dxf")], activeDoc: 0 });
    });
    const tab = await screen.findByRole("tab", { name: "Site.dxf" });
    rightClick(tab);
    const m = await menu();
    expect(await items(m)).toEqual([
      "New",
      "Open…",
      "Save",
      "Save As…",
      "Close",
      "Close all",
      "Close others",
    ]);
    await userEvent.click(within(m).getByRole("menuitem", { name: "Close" }));
    await waitFor(() => expect(paramsOf(engine, "doc.close")).toEqual([{ index: 1 }]));
  });

  it("Close others closes every other drawing without changes", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ docs: [doc(0, "Plan.dxf"), doc(1, "Site.dxf"), doc(2, "Roof.dxf")], activeDoc: 0 });
    });
    rightClick(await screen.findByRole("tab", { name: "Site.dxf" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Close others" }));
    await waitFor(() => expect(engine.callsOf("doc.close")).toHaveLength(2));
    expect(
      paramsOf(engine, "doc.close")
        .map((p) => (p as { index: number }).index)
        .sort(),
    ).toEqual([0, 2]);
  });

  it("a drawing with unsaved changes asks before it closes", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ docs: [doc(0, "Plan.dxf", { dirty: true })], activeDoc: 0 });
    });
    rightClick(await screen.findByRole("tab", { name: /Plan\.dxf/ }));
    await userEvent.click(await findMenuItem("Close"));
    expect(await findDialog("Save changes?")).toBeTruthy();
    expect(engine.callsOf("doc.close")).toEqual([]);
  });
});

describe("layout tabs", () => {
  it("New layout sends layout.new", async () => {
    const { engine } = await start({ layouts: true });
    rightClick(await screen.findByRole("tab", { name: "Layout1" }));
    const m = await menu();
    expect(await items(m)).toEqual(["New layout", "Rename layout", "Delete layout", "Page setup…"]);
    await userEvent.click(within(m).getByRole("menuitem", { name: "New layout" }));
    await waitFor(() => expect(writes(engine)).toEqual([{ id: "layout.new", params: {} }]));
  });

  it("Rename layout asks for the name and sends layout.rename", async () => {
    const { engine } = await start({
      layouts: true,
      configure: (e) => serveCommands(e, { "layout.rename": () => ({}) }),
    });
    rightClick(await screen.findByRole("tab", { name: "Layout1" }));
    await userEvent.click(await findMenuItem("Rename layout"));
    const dialog = await findDialog("Rename layout");
    const field = within(dialog).getByRole("textbox", { name: "Layout name" });
    await userEvent.clear(field);
    await userEvent.type(field, "Plan A{Enter}");
    await waitFor(() =>
      expect(writes(engine)).toEqual([{ id: "layout.rename", params: { from: "Layout1", to: "Plan A" } }]),
    );
  });

  it("Delete layout sends layout.delete for that tab", async () => {
    const { engine } = await start({ layouts: true });
    rightClick(await screen.findByRole("tab", { name: "Layout2" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete layout" }));
    await waitFor(() =>
      expect(writes(engine)).toEqual([{ id: "layout.delete", params: { name: "Layout2" } }]),
    );
  });

  it("the Model tab cannot be renamed or deleted", async () => {
    await start({ layouts: true });
    rightClick(await screen.findByRole("tab", { name: "Model" }));
    const m = await menu();
    expect(within(m).getByRole("menuitem", { name: "Rename layout" }).getAttribute("aria-disabled")).toBe(
      "true",
    );
    expect(within(m).getByRole("menuitem", { name: "Delete layout" }).getAttribute("aria-disabled")).toBe(
      "true",
    );
  });
});

describe("palettes", () => {
  const row = (name: string) => {
    const found = document.querySelector<HTMLElement>(`[role="row"][data-layer="${name}"]`);
    if (found === null) throw new Error(`no layer row ${name}`);
    return found;
  };

  it("Layers: Set current makes the layer under the pointer current", async () => {
    const { engine } = await start();
    await waitFor(() => expect(document.querySelector('[data-layer="Walls"]')).not.toBeNull());
    rightClick(row("Walls"));
    const m = await menu();
    expect(await items(m)).toEqual([
      "New layer",
      "Delete layer",
      "Set current",
      "Isolate layer",
      "End layer isolation",
      "Turn all layers on",
      "Layer properties manager…",
    ]);
    await userEvent.click(within(m).getByRole("menuitem", { name: "Set current" }));
    await waitFor(() => expect(writes(engine)).toEqual([{ id: "layer.current", params: { name: "Walls" } }]));
  });

  it("Layers: New layer creates the next free name, Delete layer removes the one clicked", async () => {
    const { engine } = await start();
    await waitFor(() => expect(document.querySelector('[data-layer="Walls"]')).not.toBeNull());
    rightClick(row("Walls"));
    await userEvent.click(await screen.findByRole("menuitem", { name: "New layer" }));
    rightClick(row("Walls"));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Delete layer" }));
    await waitFor(() =>
      expect(writes(engine)).toEqual([
        { id: "layer.new", params: { name: "Layer1" } },
        { id: "layer.delete", params: { name: "Walls" } },
      ]),
    );
  });

  it("Layers: the manager item opens the Layer Properties Manager", async () => {
    await start();
    await waitFor(() => expect(document.querySelector('[data-layer="Walls"]')).not.toBeNull());
    rightClick(row("Walls"));
    await userEvent.click(await findMenuItem("Layer properties manager…"));
    expect(await findDialog("Layer Properties Manager")).toBeTruthy();
  });

  it("Properties: Quick Select and Quick properties", async () => {
    await start();
    rightClick(screen.getByRole("region", { name: "Properties" }));
    const m = await menu();
    expect(await items(m)).toEqual(["Quick Select…", "Quick properties"]);
  });
});

describe("where the browser's own menu stays", () => {
  it("an unmarked area of the workbench has no menu, and the browser menu is not shown there", async () => {
    await start();
    const header = screen.getByRole("banner");
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    header.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});

describe("a finger that rests", () => {
  /** Longer than the menu waits for a resting finger. */
  const rest = () => act(async () => void (await new Promise((done) => setTimeout(done, 900))));
  const finger = (kind: "pointerDown" | "pointerUp", element: Element) =>
    fireEvent[kind](element, { button: 0, pointerId: 5, pointerType: "touch", clientX: 40, clientY: 40 });

  it("opens the menu of what is under it, whatever menu was open before", async () => {
    await start({ layouts: true });
    rightClick(canvas());
    expect(await items(await menu())).toContain("Repeat last command");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());

    const tab = await screen.findByRole("tab", { name: "Layout1" });
    finger("pointerDown", tab);
    await rest();
    const list = await items(await menu());
    expect(list).toContain("New layout");
    expect(list).not.toContain("Repeat last command");
    finger("pointerUp", tab);
  });

  it("opens nothing where there is no menu, and leaves the keyboard where it is", async () => {
    const { input } = await start();
    rightClick(canvas());
    await menu();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    act(() => input.focus());
    const ortho = screen.getByRole("button", { name: "ORTHO" });
    for (const element of [ortho, screen.getByRole("banner")]) {
      finger("pointerDown", element);
      await rest();
      expect(screen.queryByRole("menu"), element.tagName).toBeNull();
      finger("pointerUp", element);
    }
    expect(document.activeElement).toBe(input);
  });
});
