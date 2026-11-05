// The Plot Style Tables dialog (STYLESMANAGER, File > Plot Styles…): lists the tables, edits the pens through
// `stylesmanager` commands, and every colour swatch opens the colour picker (R-39).
import type { JsonValue } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { serveCommands, writes } from "../../../../test/dialogs.ts";
import { COMMANDS, command, doc, workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, findSheet, pickerLoaded, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import { useRecentColors } from "../pickers/recentColors.ts";

const REGISTRY = [
  ...COMMANDS,
  command("stylesmanager", "Plot Style Manager...", {
    menu: ["File", "Plot Styles..."],
    interactive: false,
  }),
  command("plotstyle", "Plot Style...", { menu: ["Format", "Plot Style..."], interactive: false }),
];

type Row = { name: string; [key: string]: JsonValue };
interface Table {
  name: string;
  description: string;
  kind: "colorDependent" | "named";
  inDrawing: boolean;
  builtin: boolean;
  styles: Row[];
}

/** A small stand-in for the engine's `stylesmanager`: the answers have the engine's shape. */
interface StylesState {
  tables: Table[];
  mode: "colorDependent" | "named";
  layouts: Array<{ name: string; plotStyleTable: string; displayPlotStyles: boolean }>;
}

function serveStyles(engine: FakeEngine): StylesState {
  const state: StylesState = {
    mode: "colorDependent",
    layouts: [
      { name: "Layout1", plotStyleTable: "None", displayPlotStyles: false },
      { name: "Layout2", plotStyleTable: "monochrome.ctb", displayPlotStyles: false },
    ],
    tables: [
      {
        name: "monochrome.ctb",
        description: "All black",
        kind: "colorDependent",
        inDrawing: false,
        builtin: true,
        styles: [
          { name: "Color_1", color: "#000000" },
          { name: "Color_2", color: "#000000" },
          { name: "Color_3" },
        ],
      },
      {
        name: "pens.stb",
        description: "",
        kind: "named",
        inDrawing: true,
        builtin: false,
        styles: [{ name: "Normal" }, { name: "Wall", lineweight: 35 }],
      },
    ],
  };
  const summary = (t: Table) => ({
    name: t.name,
    description: t.description,
    kind: t.kind,
    styles: t.styles.length,
    inDrawing: t.inDrawing,
    builtin: t.builtin,
  });
  serveCommands(engine, {
    stylesmanager: (params) => {
      const p = params as Record<string, JsonValue>;
      const find = () => state.tables.find((t) => t.name === p.name);
      switch (p.action) {
        case "get": {
          const t = find();
          return t === undefined ? { refuse: "no such table" } : { ...summary(t), styles: t.styles };
        }
        case "set": {
          const t = find();
          if (t === undefined) return { refuse: "no such table" };
          // Editing a built-in table keeps a copy in the drawing.
          t.inDrawing = true;
          t.builtin = false;
          if (typeof p.removeStyle === "string") t.styles = t.styles.filter((s) => s.name !== p.removeStyle);
          const style = p.style as Record<string, JsonValue> | undefined;
          if (style !== undefined) {
            let row = t.styles.find((s) => s.name === style.name);
            if (row === undefined) {
              row = { name: String(style.name) };
              t.styles.push(row);
            }
            for (const [k, v] of Object.entries(style)) {
              if (k === "name") continue;
              if (v === null) delete row[k];
              else row[k] = k === "lineweight" && typeof v === "number" ? Math.round(v * 100) : v;
            }
          }
          return { ...summary(t), styles: t.styles };
        }
        case "new": {
          const kind = p.kind === "named" ? "named" : "colorDependent";
          const name = `${String(p.name)}${kind === "named" ? ".stb" : ".ctb"}`;
          const t: Table = {
            name,
            description: "",
            kind,
            inDrawing: true,
            builtin: false,
            styles: kind === "named" ? [{ name: "Normal" }] : [{ name: "Color_1" }],
          };
          state.tables.push(t);
          return summary(t);
        }
        case "delete":
          state.tables = state.tables.filter((t) => t.name !== p.name);
          return { deleted: String(p.name) };
        case "copy": {
          const from = find();
          if (from === undefined) return { refuse: "no such table" };
          const ext = from.kind === "named" ? ".stb" : ".ctb";
          const copy: Table = {
            ...from,
            name: `${String(p.to)}${ext}`,
            inDrawing: true,
            builtin: false,
            styles: from.styles.map((s) => ({ ...s })),
          };
          state.tables.push(copy);
          return summary(copy);
        }
        case "rename": {
          const t = find();
          if (t === undefined || !t.inDrawing) return { refuse: "the drawing keeps no such table" };
          t.name = `${String(p.to)}${t.kind === "named" ? ".stb" : ".ctb"}`;
          return summary(t);
        }
        case "assign": {
          const layout = state.layouts.find((l) => l.name === p.layout);
          if (layout === undefined) return { refuse: "no such layout" };
          layout.plotStyleTable = String(p.name);
          const t = state.tables.find((x) => x.name === p.name);
          return {
            layout: layout.name,
            plotStyleTable: layout.plotStyleTable,
            warnings:
              t !== undefined && (t.kind === "named") !== (state.mode === "named")
                ? [`\`${t.name}\` is of the other kind than the drawing's plot style mode`]
                : [],
          };
        }
        case "mode":
          state.mode = p.mode === "named" ? "named" : "colorDependent";
          return { mode: state.mode, changed: true, warnings: [] };
        default:
          return { tables: state.tables.map(summary), mode: state.mode, layouts: state.layouts };
      }
    },
  });
  return state;
}

beforeEach(async () => {
  resetStorage();
  useRecentColors.setState({ colors: [] });
  await page.viewport(1440, 900);
});

async function start() {
  const engine = workbenchEngine({ commands: REGISTRY });
  engine.handle("engine.hello", () => ({
    delta: {
      prompt: { text: "Command:", active: null },
      running: null,
      docs: [doc(0, "Site plan.dxf")],
      activeDoc: 0,
      selection: [],
    },
  }));
  const state = serveStyles(engine);
  const view = await renderWithEngine(engine);
  return { ...view, engine, state };
}

async function openFromMenu(): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await userEvent.click(await findMenuItem(/^Plot Styles/));
  const dialog = await findDialog("Plot Style Tables");
  await waitFor(() => expect(within(dialog).getAllByRole("option").length).toBeGreaterThan(0));
  return dialog;
}

const sets = (engine: FakeEngine) =>
  writes(engine)
    .filter((c) => c.id === "stylesmanager")
    .map((c) => c.params as Record<string, JsonValue>)
    .filter((p) => !["list", "get", "save"].includes(String(p.action)));

describe("Plot Style Tables dialog", () => {
  it("opens from File > Plot Styles… on the first table and lists its pens", async () => {
    await start();
    const dialog = await openFromMenu();
    expect(within(dialog).getByRole("combobox", { name: "Plot style table" }).textContent).toContain(
      "monochrome.ctb",
    );
    expect(
      within(dialog)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual([
      expect.stringContaining("Color_1"),
      expect.stringContaining("Color_2"),
      expect.stringContaining("Color_3"),
    ]);
    expect(within(dialog).getByText(/Color-dependent table/)).toBeTruthy();
    assertNoNativeControls(dialog);
  });

  it("PLOTSTYLE and STYLESMANAGER typed at Command: open it", async () => {
    const { input } = await start();
    await userEvent.type(input, "stylesmanager{Enter}");
    await findDialog("Plot Style Tables");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await userEvent.type(input, "plotstyle{Enter}");
    await findDialog("Plot Style Tables");
  });

  it("a pen's colour swatch opens the colour picker and the pick is one stylesmanager command", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu();
    // The swatch in the row of the pen, and the one in the editor: both open the picker.
    const swatches = within(dialog).getAllByRole("button", { name: /^Pen color of Color_1/ });
    expect(swatches).toHaveLength(2);
    await userEvent.click(swatches[1] as HTMLElement);
    const popover = await pickerLoaded(await screen.findByRole("dialog", { name: "Pen color of Color_1" }));
    await userEvent.click(within(popover).getByRole("tab", { name: "True Color" }));
    const hex = within(popover).getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "336699{Enter}");
    await waitFor(() =>
      expect(sets(engine)).toEqual([
        { action: "set", name: "monochrome.ctb", style: { name: "Color_1", color: "#336699" } },
      ]),
    );
    // The table is now kept in the drawing, which the list says.
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Plot style table" }).textContent).toContain(
        "in this drawing",
      ),
    );
  });

  it("Use object color clears the pen's colour", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu();
    await userEvent.click(
      within(dialog).getAllByRole("button", { name: /^Pen color of Color_1/ })[1] as HTMLElement,
    );
    const popover = await pickerLoaded(await screen.findByRole("dialog", { name: "Pen color of Color_1" }));
    await userEvent.click(within(popover).getByRole("button", { name: /Use object color/ }));
    await waitFor(() =>
      expect(sets(engine)).toEqual([
        { action: "set", name: "monochrome.ctb", style: { name: "Color_1", color: null } },
      ]),
    );
  });

  it("changes lineweight, screening, grayscale and line end with one command each", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Lineweight" }));
    await userEvent.click(await screen.findByRole("option", { name: "0.35 mm" }));
    await waitFor(() => expect(sets(engine).length).toBe(1));
    const screening = within(dialog).getByRole("textbox", { name: "Screening (%)" });
    await userEvent.clear(screening);
    await userEvent.type(screening, "40{Enter}");
    await waitFor(() => expect(sets(engine).length).toBe(2));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Print in shades of gray" }));
    await waitFor(() => expect(sets(engine).length).toBe(3));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Line end" }));
    await userEvent.click(await screen.findByRole("option", { name: "Round" }));
    await waitFor(() => expect(sets(engine).length).toBe(4));
    expect(sets(engine).map((p) => (p.style as Record<string, JsonValue>) ?? {})).toEqual([
      { name: "Color_1", lineweight: 0.35 },
      { name: "Color_1", screening: 40 },
      { name: "Color_1", grayscale: true },
      { name: "Color_1", end: "round" },
    ]);
  });

  it("assigns a table to a layout, one stylesmanager command, and says what the engine warns about", async () => {
    const { engine, state } = await start();
    const dialog = await openFromMenu();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Layout1" }));
    await userEvent.click(await screen.findByRole("option", { name: "pens.stb" }));
    await waitFor(() => expect(sets(engine).length).toBe(1));
    expect(sets(engine)[0]).toEqual({ action: "assign", name: "pens.stb", layout: "Layout1" });
    expect(state.layouts[0]?.plotStyleTable).toBe("pens.stb");
    // A named table in a colour-dependent drawing: the engine's warning is shown.
    expect(await within(dialog).findByText(/other kind than the drawing's plot style mode/)).toBeTruthy();
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Layout1" }).textContent).toContain("pens.stb"),
    );
    // And back to no table.
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Layout1" }));
    await userEvent.click(await screen.findByRole("option", { name: "None" }));
    await waitFor(() => expect(sets(engine).length).toBe(2));
    expect(sets(engine)[1]).toEqual({ action: "assign", name: "None", layout: "Layout1" });
  });

  it("switches the drawing's plot style mode", async () => {
    const { engine, state } = await start();
    const dialog = await openFromMenu();
    const mode = within(dialog).getByRole("radiogroup", { name: "Plot style mode" });
    expect(
      within(mode).getByRole("radio", { name: "Color-dependent (.ctb)" }).getAttribute("aria-checked"),
    ).toBe("true");
    await userEvent.click(within(mode).getByRole("radio", { name: "Named (.stb)" }));
    await waitFor(() => expect(sets(engine).length).toBe(1));
    expect(sets(engine)[0]).toEqual({ action: "mode", mode: "named" });
    expect(state.mode).toBe("named");
  });

  it("copies a table and renames one the drawing keeps; a built-in table can only be copied", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu();
    // monochrome.ctb is built in: no Rename.
    expect(within(dialog).getByRole("button", { name: "Rename…" })).toHaveProperty("disabled", true);
    await userEvent.click(within(dialog).getByRole("button", { name: "Copy…" }));
    const field = within(dialog).getByRole("textbox", { name: "New name" });
    expect((field as HTMLInputElement).value).toBe("monochrome copy");
    await userEvent.clear(field);
    await userEvent.type(field, "plans");
    await userEvent.click(within(dialog).getByRole("button", { name: "Copy" }));
    await waitFor(() => expect(sets(engine).length).toBe(1));
    expect(sets(engine)[0]).toEqual({ action: "copy", name: "monochrome.ctb", to: "plans" });
    // The copy is shown and belongs to the drawing: it can be renamed.
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Plot style table" }).textContent).toContain(
        "plans.ctb",
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename…" }));
    const rename = within(dialog).getByRole("textbox", { name: "New name" });
    await userEvent.clear(rename);
    await userEvent.type(rename, "site plans");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename" }));
    await waitFor(() => expect(sets(engine).length).toBe(2));
    expect(sets(engine)[1]).toEqual({ action: "rename", name: "plans.ctb", to: "site plans" });
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Plot style table" }).textContent).toContain(
        "site plans.ctb",
      ),
    );
  });

  it("goes to the pen of an index color, and says when the table has none", async () => {
    await start();
    const dialog = await openFromMenu();
    const index = within(dialog).getByRole("textbox", { name: "Go to index color (1-255)" });
    await userEvent.type(index, "3{Enter}");
    await waitFor(() =>
      expect(
        within(dialog)
          .getAllByRole("option")
          .find((o) => o.getAttribute("aria-selected") === "true")?.textContent,
      ).toContain("Color_3"),
    );
    await userEvent.clear(index);
    await userEvent.type(index, "9{Enter}");
    expect((await within(dialog).findByRole("alert")).textContent).toContain("no pen for index color 9");
    // A named table has no index colours to go to.
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Plot style table" }));
    await userEvent.click(await screen.findByRole("option", { name: /pens\.stb/ }));
    await waitFor(() =>
      expect(within(dialog).queryByRole("textbox", { name: "Go to index color (1-255)" })).toBeNull(),
    );
  });

  it("a named table adds and removes pens", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Plot style table" }));
    await userEvent.click(await screen.findByRole("option", { name: /pens\.stb/ }));
    await waitFor(() => expect(within(dialog).getByRole("option", { name: /Wall/ })).toBeTruthy());
    await userEvent.type(within(dialog).getByRole("textbox", { name: "New pen" }), "Door");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(within(dialog).getByRole("option", { name: /Door/ })).toBeTruthy());
    await userEvent.click(within(dialog).getByRole("button", { name: "Remove This Pen" }));
    await waitFor(() => expect(within(dialog).queryByRole("option", { name: /Door/ })).toBeNull());
    expect(sets(engine).map((p) => p.removeStyle ?? (p.style as { name: string }).name)).toEqual([
      "Door",
      "Door",
    ]);
  });

  it("creates a table and deletes one the drawing keeps; built-in tables cannot be deleted", async () => {
    const { engine, state } = await start();
    const dialog = await openFromMenu();
    expect(within(dialog).getByRole("button", { name: "Delete Table" })).toHaveProperty("disabled", true);
    await userEvent.click(within(dialog).getByRole("button", { name: "New Table…" }));
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    await userEvent.type(name, "Draft");
    await userEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(state.tables.map((t) => t.name)).toContain("Draft.ctb"));
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Plot style table" }).textContent).toContain(
        "Draft.ctb",
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete Table" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete the Table" }));
    await waitFor(() => expect(state.tables.map((t) => t.name)).not.toContain("Draft.ctb"));
    expect(sets(engine).map((p) => p.action)).toEqual(["new", "delete"]);
  });

  it("shows the engine's refusal", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu();
    engine.handle("cmd.execute", ({ id, params }) => {
      if (id === "stylesmanager" && (params as { action?: string }).action === "set") {
        return {
          error: { code: "badParams" as const, message: "`screening` must be 0 to 100", command: id },
        };
      }
      return undefined;
    });
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Print in shades of gray" }));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("must be 0 to 100");
  });

  it("fits a phone: a sheet with nothing wider than the screen", async () => {
    const { input } = await start();
    await page.viewport(360, 740);
    await userEvent.type(input, "stylesmanager{Enter}");
    const sheet = await findSheet("Plot Style Tables");
    await waitFor(() => expect(within(sheet).getAllByRole("option").length).toBeGreaterThan(0));
    await waitFor(() => {
      const box = sheet.getBoundingClientRect();
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.right).toBeLessThanOrEqual(360);
      expect(box.bottom).toBeLessThanOrEqual(740);
    });
    for (const el of sheet.querySelectorAll<HTMLElement>("button, input, [role=combobox]")) {
      expect(el.getBoundingClientRect().right).toBeLessThanOrEqual(360);
    }
    assertNoNativeControls(sheet);
  });
});
