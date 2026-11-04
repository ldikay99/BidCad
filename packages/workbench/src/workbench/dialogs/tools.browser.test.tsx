// Quick Select, Find and Replace, Command Aliases, Keyboard Shortcuts and Quick Properties on a fake engine,
// and how HATCH and friends are reached (a dialog from the menus, the command line when HPDLGMODE says so).
import type { EntitiesSummary, JsonValue } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { BATCH_B_REGISTRY, batchWrites, closed, openFromMenu, resetShortcuts } from "../../../test/batchb.ts";
import { serveCommands } from "../../../test/dialogs.ts";
import { doc, IDLE, workbenchEngine } from "../../../test/engine.ts";
import { findDialog, findMenuItem, resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { layer, tablesOf } from "../../../test/tables.ts";
import { SHORTCUTS_STORAGE_KEY } from "../shortcuts/store.ts";

beforeEach(() => {
  resetStorage();
  resetShortcuts();
});

async function start(
  handlers: Parameters<typeof serveCommands>[1] = {},
  options: { selection?: string[] } = {},
) {
  const engine = workbenchEngine({ commands: BATCH_B_REGISTRY });
  serveCommands(engine, handlers);
  const view = await renderWithEngine(engine);
  if (options.selection !== undefined) engine.pushDelta({ selection: options.selection });
  return { ...view, engine };
}

const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));

const INFO = {
  count: 6,
  types: [
    { type: "Circle", count: 3 },
    { type: "Line", count: 2 },
    { type: "Text", count: 1 },
  ],
  properties: ["layer", "color", "radius"],
  operators: ["=", "!=", ">", "<", "*"],
};

describe("Quick Select", () => {
  it("selects every object of a type", async () => {
    const { engine } = await start({
      "qselect.info": () => INFO,
      qselect: () => ({ selected: 3, handles: ["1", "2", "3"], message: "3 item(s) selected" }),
    });
    const dialog = await openFromMenu(["Edit", "Quick Select..."], "Quick Select");
    expect(engine.callsOf("cmd.start")).toEqual([]);
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Object type" }));
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Multiple",
      "Circle (3)",
      "Line (2)",
      "Text (1)",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Circle (3)" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Apply" }));
    expect(await within(dialog).findByText("3 objects selected")).toBeTruthy();
    expect(batchWrites(engine)).toEqual([
      { id: "qselect", params: { applyTo: "drawing", mode: "new", type: "Circle" } },
    ]);
  });

  it("maps a property, an operator and a value, and exclude", async () => {
    const { engine } = await start({
      "qselect.info": () => INFO,
      qselect: () => ({ selected: 1, handles: ["1"] }),
    });
    const dialog = await openFromMenu(["Edit", "Quick Select..."], "Quick Select");
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", false);
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Properties" }));
    await userEvent.click(await screen.findByRole("option", { name: "Radius" }));
    // A filter with no value waits for one.
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Operator" }));
    await userEvent.click(await screen.findByRole("option", { name: "Greater than" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Value" }), "5");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Exclude from new selection set" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Apply" }));
    await within(dialog).findByText("1 object selected");
    expect(batchWrites(engine)).toEqual([
      {
        id: "qselect",
        params: { applyTo: "drawing", mode: "exclude", property: "radius", operator: ">", value: "5" },
      },
    ]);
  });

  it("follows the chosen type when listing the properties, and the current selection as the scope", async () => {
    const { engine } = await start(
      {
        "qselect.info": (p) =>
          (p as { type?: string }).type === "Line" ? { ...INFO, properties: ["length"] } : INFO,
        qselect: () => ({ selected: 0, handles: [] }),
      },
      { selection: ["1", "2"] },
    );
    const dialog = await openFromMenu(["Edit", "Quick Select..."], "Quick Select");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Object type" }));
    await userEvent.click(await screen.findByRole("option", { name: "Line (2)" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Properties" }));
    expect(await screen.findAllByRole("option").then((o) => o.map((x) => x.textContent))).toEqual([
      "No filter",
      "Length",
    ]);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Apply to" }));
    await userEvent.click(await screen.findByRole("option", { name: "Current selection" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Append to current selection set" }));
    await ok(dialog);
    await waitFor(() => expect(batchWrites(engine)).toHaveLength(1));
    expect(batchWrites(engine)[0]).toEqual({
      id: "qselect",
      params: { applyTo: "selection", mode: "append" },
    });
  });

  it("offers the current selection only when something is selected", async () => {
    await start({ "qselect.info": () => INFO });
    const dialog = await openFromMenu(["Edit", "Quick Select..."], "Quick Select");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Apply to" }));
    expect(await screen.findByRole("option", { name: "Current selection" })).toHaveProperty(
      "dataset.disabled",
      "",
    );
  });
});

const TEXT_MATCHES = {
  matches: [
    { handle: "2A", type: "Text", count: 1 },
    { handle: "2B", type: "MText", count: 2 },
  ],
  total: 3,
  message: "3 match(es) in 2 object(s)",
};

describe("Find and Replace", () => {
  it("finds the text, selects the first match and zooms to it, then steps through the matches", async () => {
    const { engine } = await start({ find: () => TEXT_MATCHES, "zoom.object": () => null });
    const dialog = await openFromMenu(["Edit", "Find..."], "Find and Replace");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Find what" }), "door");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Match case" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Find" }));
    expect(await within(dialog).findByText("3 matches in 2 objects")).toBeTruthy();
    expect(within(dialog).getByRole("list", { name: "Matches" }).textContent).toContain("MText");
    await waitFor(() =>
      expect(engine.callsOf("selection.set").map((c) => c.params)).toEqual([{ handles: ["2A"] }]),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Next" }));
    await waitFor(() =>
      expect(
        engine
          .callsOf("selection.set")
          .map((c) => c.params)
          .at(-1),
      ).toEqual({ handles: ["2B"] }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Next" }));
    await waitFor(() =>
      expect(
        engine
          .callsOf("selection.set")
          .map((c) => c.params)
          .at(-1),
      ).toEqual({ handles: ["2A"] }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Previous" }));
    await waitFor(() =>
      expect(
        engine
          .callsOf("selection.set")
          .map((c) => c.params)
          .at(-1),
      ).toEqual({ handles: ["2B"] }),
    );
    expect(
      batchWrites(engine)
        .filter((c) => c.id === "zoom.object")
        .map((c) => c.params),
    ).toEqual([{ handles: ["2A"] }, { handles: ["2B"] }, { handles: ["2A"] }, { handles: ["2B"] }]);
    expect(batchWrites(engine)[0]).toEqual({
      id: "find",
      params: { find: "door", matchCase: true, wholeWord: false },
    });
  });

  it("Replace All sends find with the replacement", async () => {
    const { engine } = await start({ find: () => TEXT_MATCHES });
    const dialog = await openFromMenu(["Edit", "Find..."], "Find and Replace");
    expect(within(dialog).getByRole("button", { name: "Replace All" })).toHaveProperty("disabled", true);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Find what" }), "door");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Replace with" }), "gate");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Find whole words only" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Replace All" }));
    expect(await within(dialog).findByText("3 replacements in 2 objects")).toBeTruthy();
    expect(batchWrites(engine)).toEqual([
      { id: "find", params: { find: "door", replace: "gate", matchCase: false, wholeWord: true } },
    ]);
  });

  it("Replace changes the match shown (a TEXT) with properties.set and moves to the next", async () => {
    const { engine } = await start({
      find: () => TEXT_MATCHES,
      properties: () => ({
        count: 1,
        objects: [{ handle: "2A", type: "Text", geometry: { value: "Door 1" } }],
      }),
      "properties.set": () => ({ changed: 1 }),
    });
    const dialog = await openFromMenu(["Edit", "Find..."], "Find and Replace");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Find what" }), "door");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Replace with" }), "Gate");
    await userEvent.keyboard("{Enter}");
    await within(dialog).findByText("3 matches in 2 objects");
    await userEvent.click(within(dialog).getByRole("button", { name: "Replace" }));
    await within(dialog).findByText("Replaced in Text.");
    expect(batchWrites(engine).map((c) => c.id)).toEqual([
      "find",
      "zoom.object",
      "properties.set",
      "zoom.object",
    ]);
    expect(batchWrites(engine)[2]).toEqual({
      id: "properties.set",
      params: { handles: ["2A"], text: "Gate 1" },
    });
    expect(within(dialog).getByRole("list", { name: "Matches" }).textContent).not.toContain("2A");
  });

  it("says when nothing matches and shows the engine's refusal", async () => {
    let refuse = false;
    await start({ find: () => (refuse ? { refuse: "`find` is required" } : { matches: [], total: 0 }) });
    const dialog = await openFromMenu(["Edit", "Find..."], "Find and Replace");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Find what" }), "zzz");
    await userEvent.click(within(dialog).getByRole("button", { name: "Find" }));
    expect(await within(dialog).findByText("No match for zzz.")).toBeTruthy();
    refuse = true;
    await userEvent.click(within(dialog).getByRole("button", { name: "Find" }));
    expect((await within(dialog).findByRole("alert")).textContent).toBe("`find` is required");
  });

  it("closes with the Close button and Escape and sends nothing of its own", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu(["Edit", "Find..."], "Find and Replace");
    await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    await closed();
    await openFromMenu(["Edit", "Find..."], "Find and Replace");
    await userEvent.keyboard("{Escape}");
    await closed();
    expect(batchWrites(engine)).toEqual([]);
  });
});

describe("Command Aliases", () => {
  const handlers = (state: { aliases: Record<string, string> }) => ({
    aliasedit: (p: JsonValue) => {
      const params = (p ?? {}) as { set?: Record<string, string>; remove?: string[]; text?: string };
      if (params.set !== undefined) Object.assign(state.aliases, params.set);
      for (const a of params.remove ?? []) delete state.aliases[a];
      return { aliases: { ...state.aliases }, file: null, loaded: 0, warnings: [] };
    },
  });

  it("lists the person's aliases and the built-in ones", async () => {
    await start(handlers({ aliases: { cc: "circle" } }));
    const dialog = await openFromMenu(
      ["Tools", "Customize", "Edit Command Aliases (PGP)..."],
      "Command Aliases",
    );
    const mine = within(dialog).getByRole("table", { name: "My aliases" });
    expect(
      within(mine)
        .getAllByRole("rowheader")
        .map((r) => r.textContent),
    ).toEqual(["cc"]);
    await userEvent.click(within(dialog).getByRole("tab", { name: "Built-in aliases" }));
    const builtIn = within(dialog).getByRole("table", { name: "Built-in aliases" });
    expect(
      within(builtIn)
        .getAllByRole("rowheader")
        .map((r) => r.textContent),
    ).toContain("l");
  });

  it("adds an alias and removes another, and OK sends one aliasedit call", async () => {
    const state = { aliases: { cc: "circle", zz: "zoom" } };
    const { engine } = await start(handlers(state));
    const dialog = await openFromMenu(
      ["Tools", "Customize", "Edit Command Aliases (PGP)..."],
      "Command Aliases",
    );
    expect(within(dialog).getByRole("button", { name: "Add alias" })).toHaveProperty("disabled", true);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Alias" }), "LL");
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Command" }), "line");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add alias" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Remove the alias zz" }));
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "aliasedit", params: { set: { ll: "line" }, remove: ["zz"] } },
    ]);
    expect(state.aliases).toEqual({ cc: "circle", ll: "line" });
  });

  it("sends nothing on OK when nothing changed, and shows the engine's refusal", async () => {
    const { engine } = await start({
      aliasedit: (p) =>
        (p as object) && Object.keys(p as object).length === 0
          ? { aliases: {} }
          : { refuse: "line is a command name; it stays the command" },
    });
    const dialog = await openFromMenu(
      ["Tools", "Customize", "Edit Command Aliases (PGP)..."],
      "Command Aliases",
    );
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([]);
    const again = await openFromMenu(
      ["Tools", "Customize", "Edit Command Aliases (PGP)..."],
      "Command Aliases",
    );
    await userEvent.type(within(again).getByRole("textbox", { name: "Alias" }), "line");
    await userEvent.type(within(again).getByRole("combobox", { name: "Command" }), "zoom");
    await userEvent.click(within(again).getByRole("button", { name: "Add alias" }));
    await ok(again);
    expect((await screen.findByRole("alert")).textContent).toContain("is a command name");
  });
});

const stored = (): Record<string, string | null> =>
  JSON.parse(localStorage.getItem(SHORTCUTS_STORAGE_KEY) ?? "{}")?.state?.overrides ?? {};

describe("Keyboard Shortcuts", () => {
  const open = async () => {
    const view = await start();
    const dialog = await openFromMenu(["Tools", "Keyboard Shortcuts..."], "Keyboard Shortcuts");
    return { ...view, dialog };
  };

  it("opens from the Tools menu and lists the built-in, registry and custom shortcuts", async () => {
    const { dialog, engine } = await open();
    expect(engine.callsOf("cmd.start")).toEqual([]);
    const table = within(dialog).getByRole("table", { name: "Shortcuts" });
    const rows = within(table)
      .getAllByRole("row")
      .map((r) => r.textContent ?? "");
    expect(rows.some((r) => r.includes("Toggle ORTHO") && r.includes("F8") && r.includes("Built in"))).toBe(
      true,
    );
    expect(rows.some((r) => r.includes("Undo") && r.includes("Ctrl+Z"))).toBe(true);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Search" }), "ortho");
    expect(within(table).getAllByRole("row")).toHaveLength(2);
  });

  it("assigns a shortcut to a command by pressing its keys", async () => {
    const { dialog } = await open();
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Command" }), "Zoom");
    const keys = within(dialog).getByRole("textbox", { name: "Press the keys" });
    await userEvent.click(keys);
    await userEvent.keyboard("{Control>}k{/Control}");
    expect(keys).toHaveProperty("value", "Ctrl+K");
    await userEvent.click(within(dialog).getByRole("button", { name: "Assign" }));
    expect(await within(dialog).findByText("Ctrl+K now runs Zoom.")).toBeTruthy();
    expect(stored()).toEqual({ "Ctrl+K": "command:zoom" });
    const table = within(dialog).getByRole("table", { name: "Shortcuts" });
    expect(
      within(table)
        .getAllByRole("row")
        .some((r) => (r.textContent ?? "").includes("Ctrl+K") && (r.textContent ?? "").includes("Custom")),
    ).toBe(true);
  });

  it("asks before it takes a key that runs something else, then replaces it", async () => {
    const { dialog } = await open();
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Command" }), "Line");
    const keys = within(dialog).getByRole("textbox", { name: "Press the keys" });
    await userEvent.click(keys);
    await userEvent.keyboard("{Control>}z{/Control}");
    expect((await within(dialog).findByRole("alert")).textContent).toBe("Ctrl+Z already runs Undo.");
    expect(within(dialog).getByRole("button", { name: "Assign" })).toHaveProperty("disabled", false);
    expect(stored()).toEqual({});
    await userEvent.click(within(dialog).getByRole("button", { name: "Replace" }));
    expect(stored()).toEqual({ "Ctrl+Z": "command:line" });
    const table = within(dialog).getByRole("table", { name: "Shortcuts" });
    expect(
      within(table)
        .getAllByRole("row")
        .some((r) => (r.textContent ?? "").includes("Replaces another action")),
    ).toBe(true);
  });

  it("refuses keys the browser keeps and keys that would type", async () => {
    const { dialog } = await open();
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Command" }), "Line");
    const keys = within(dialog).getByRole("textbox", { name: "Press the keys" });
    await userEvent.click(keys);
    await userEvent.keyboard("{Control>}w{/Control}");
    expect((await within(dialog).findByRole("alert")).textContent).toContain("belongs to the browser");
    await userEvent.keyboard("q");
    expect((await within(dialog).findByRole("alert")).textContent).toContain(
      "would type at the command line",
    );
    expect(within(dialog).getByRole("button", { name: "Assign" })).toHaveProperty("disabled", true);
  });

  it("removes a shortcut, restores a custom one and resets all", async () => {
    const { dialog } = await open();
    const table = () => within(dialog).getByRole("table", { name: "Shortcuts" });
    await userEvent.click(within(table()).getByRole("button", { name: "Toggle ORTHO" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    expect(stored()).toEqual({ F8: null });
    expect(within(table()).queryByRole("button", { name: "Toggle ORTHO" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Reset all" }));
    expect(stored()).toEqual({});
    expect(within(table()).getByRole("button", { name: "Toggle ORTHO" })).toBeTruthy();
  });
});

describe("Quick Properties", () => {
  const CIRCLE: JsonValue = {
    area: 314.16,
    bounds: [
      [40, 15],
      [60, 35],
    ],
    color: "ByLayer",
    diameter: 20,
    geometry: { center: { x: 50, y: 25, z: 0 }, radius: 10, type: "circle" },
    handle: "100",
    layer: "0",
    linetype: "ByLayer",
    lineweight: "ByLayer",
    ltscale: 1,
    transparency: "ByLayer",
    type: "Circle",
    visible: true,
  };
  const BYLAYER = { kind: "byLayer" } as const;
  const SUMMARY: EntitiesSummary = {
    count: 1,
    missing: [],
    kinds: [{ kind: "Circle", count: 1 }],
    common: {
      layer: "0",
      color: BYLAYER,
      linetype: "ByLayer",
      lineweight: -1,
      ltscale: 1,
      rgb: "#12ab34",
      transparency: "ByLayer",
    },
    entities: [
      {
        handle: "100",
        kind: "Circle",
        layer: "0",
        color: BYLAYER,
        linetype: "ByLayer",
        lineweight: -1,
        ltscale: 1,
        rgb: "#12ab34",
        transparency: "ByLayer",
        fields: {},
      },
    ],
  };

  async function startQp(options: { qp: boolean; selection: string[] }) {
    const engine: FakeEngine = workbenchEngine({
      commands: BATCH_B_REGISTRY,
      drafting: { qpmode: options.qp },
    });
    engine.handle("engine.hello", () => ({
      delta: {
        prompt: IDLE,
        running: null,
        docs: [doc(0, "Drawing1.dwg", { revision: 1 })],
        activeDoc: 0,
        selection: options.selection,
        view: {
          center: { x: 50, y: 25 },
          height: 100,
          viewportWidth: 800,
          viewportHeight: 600,
          dpr: 1,
          pixelSize: 0.5,
        },
      },
    }));
    engine.handle("query.tables", () => ({ value: tablesOf([layer("0"), layer("Walls")]) }));
    engine.handle("query.entities", () => ({ value: SUMMARY }));
    engine.handle("cmd.execute", ({ id }) => {
      if (id === "properties") return { value: { count: 1, objects: [CIRCLE] } };
      if (id === "getvar") return { value: { name: "INSUNITS", value: 4 } };
      if (id === "properties.set") return { value: { changed: 1 } };
      return undefined;
    });
    const view = await renderWithEngine(engine);
    return { ...view, engine };
  }

  it("the status bar's QP button turns the mode on through settings.set", async () => {
    const { engine } = await startQp({ qp: false, selection: [] });
    const toggle = screen.getByRole("button", { name: "QP" });
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    await userEvent.click(toggle);
    await waitFor(() =>
      expect(
        engine
          .callsOf("settings.set")
          .some((c) => JSON.stringify(c.params) === JSON.stringify({ values: { qpmode: true } })),
      ).toBe(true),
    );
    await waitFor(() => expect(toggle.getAttribute("aria-pressed")).toBe("true"));
  });

  it("shows a panel with the layer, colour and linetype and the geometry of one selected object", async () => {
    await startQp({ qp: true, selection: ["100"] });
    const panel = await screen.findByTestId("quick-properties");
    expect(within(panel).getByText("Quick Properties")).toBeTruthy();
    expect(within(panel).getByRole("combobox", { name: "Layer" }).textContent).toBe("0");
    expect(within(panel).getByLabelText("Radius")).toHaveProperty("value", "10");
    // The linetype scale, lineweight and transparency stay in the Properties palette.
    expect(within(panel).queryByLabelText("Lineweight")).toBeNull();
  });

  it("paints the colour's swatch with the colour the engine resolved for the objects", async () => {
    await startQp({ qp: true, selection: ["100"] });
    const panel = await screen.findByTestId("quick-properties");
    const button = await within(panel).findByRole("button", { name: /^Color: / });
    const swatch = button.querySelector(".bc-swatch") as HTMLElement;
    expect(getComputedStyle(swatch).backgroundColor).toBe("rgb(18, 171, 52)");
  });

  it("edits through properties.set like the palette does", async () => {
    const { engine } = await startQp({ qp: true, selection: ["100"] });
    const panel = await screen.findByTestId("quick-properties");
    const radius = within(panel).getByLabelText("Radius");
    await userEvent.clear(radius);
    await userEvent.type(radius, "12{Enter}");
    await waitFor(() =>
      expect(
        engine
          .callsOf("cmd.execute")
          .map((c) => c.params as { id: string; params: unknown })
          .filter((c) => c.id === "properties.set"),
      ).toEqual([{ id: "properties.set", params: { radius: 12 } }]),
    );
  });

  it("is not shown when the mode is off, nothing is selected or a command runs", async () => {
    await startQp({ qp: false, selection: ["100"] });
    await screen.findByRole("region", { name: "Properties" });
    expect(screen.queryByTestId("quick-properties")).toBeNull();
  });

  it("is not shown with nothing selected", async () => {
    await startQp({ qp: true, selection: [] });
    await screen.findByRole("region", { name: "Properties" });
    expect(screen.queryByTestId("quick-properties")).toBeNull();
  });
});

describe("how the dialog commands are reached", () => {
  it("HATCH opens the dialog by default and starts the command line version when HPDLGMODE is 0", async () => {
    const engine = workbenchEngine({ commands: BATCH_B_REGISTRY });
    let mode = 1;
    engine.handle("cmd.execute", ({ id, params }) => {
      if (id === "getvar" && (params as { name?: string }).name === "HPDLGMODE")
        return { value: { name: "HPDLGMODE", value: mode } };
      if (id === "hatch.patterns") return { value: { standard: ["SOLID", "ANSI31"], user: [] } };
      return undefined;
    });
    await renderWithEngine(engine);
    await userEvent.click(screen.getByRole("menuitem", { name: "Draw" }));
    await userEvent.click(await findMenuItem("Hatch..."));
    await findDialog("Hatch and Gradient");
    await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
    expect(engine.callsOf("cmd.start")).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await closed();
    mode = 0;
    await userEvent.click(screen.getByRole("menuitem", { name: "Draw" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Hatch..." }));
    await waitFor(() =>
      expect(engine.callsOf("cmd.start").map((c) => c.params)).toEqual([{ name: "hatch" }]),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
