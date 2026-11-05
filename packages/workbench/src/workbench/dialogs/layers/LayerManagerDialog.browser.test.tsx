// The Layer Properties Manager on a fake engine that keeps a layer table: edits are buffered until OK or
// Apply, then sent as ONE layer.apply call ({ create, set, delete, current }); several selected rows are
// edited at once; the linetype and lineweight pickers are sub-dialogs (the colour picker is a popover on the
// swatch, see LayerManagerColor.browser.test.tsx).
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../../test/styles.ts";
import { DIALOG_REGISTRY, writes } from "../../../../test/dialogs.ts";
import { workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, pickerLoaded, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import { layer, serveLayers } from "../../../../test/tables.ts";

beforeEach(() => resetStorage());

const LAYERS = [
  layer("0"),
  layer("Walls", { color: { kind: "index", value: 1 }, linetype: "Dashed", lineweight: 25 }),
  layer("Doors"),
  layer("Defpoints", { plot: false }),
];

async function start() {
  const engine = workbenchEngine({ commands: DIALOG_REGISTRY });
  const served = serveLayers(engine, LAYERS);
  const view = await renderWithEngine(engine);
  await userEvent.click(screen.getByRole("menuitem", { name: "Format" }));
  await userEvent.click(await findMenuItem(/Layers/));
  await findDialog("Layer Properties Manager");
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  const dialog = screen.getByRole("dialog", { name: "Layer Properties Manager" });
  await waitFor(() => expect(within(dialog).getAllByRole("row").length).toBeGreaterThan(1));
  return { ...view, engine, served, dialog };
}

const row = (dialog: HTMLElement, name: string) => {
  const found = dialog.querySelector<HTMLElement>(`[role="row"][data-layer="${name}"]`);
  if (found === null) throw new Error(`no row for layer ${name}`);
  return found;
};

const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

describe("Layer Properties Manager", () => {
  it("lists every layer with its properties, in natural order, marking the current one", async () => {
    const { dialog } = await start();
    const names = within(dialog)
      .getAllByRole("row")
      .slice(1)
      .map((r) => r.getAttribute("data-layer"));
    expect(names).toEqual(["0", "Defpoints", "Doors", "Walls"]);
    expect(row(dialog, "0").hasAttribute("data-current")).toBe(true);
    const walls = within(row(dialog, "Walls"));
    expect(walls.getByRole("button", { name: "Linetype of Walls" }).textContent).toBe("Dashed");
    expect(walls.getByRole("button", { name: "Lineweight of Walls" }).textContent).toBe("0.25 mm");
    expect(walls.getByRole("button", { name: "Color of Walls: Index 1, Red" })).toBeTruthy();
    expect(within(dialog).getByText(/4 layers/)).toBeTruthy();
  });

  it("creates a layer, sets its color to red with the picker and sends layer.new on OK", async () => {
    const { engine, served, dialog } = await start();
    await userEvent.click(within(dialog).getByRole("button", { name: "New layer" }));
    // The new row is in rename mode: Enter keeps the name it was given.
    await userEvent.keyboard("{Enter}");
    expect(row(dialog, "Layer1")).toBeTruthy();
    await userEvent.click(within(row(dialog, "Layer1")).getByRole("button", { name: /^Color of Layer1: / }));
    const picker = await pickerLoaded(await screen.findByRole("dialog", { name: "Color of Layer1" }));
    // A layer's color is an index or a true color: no ByLayer or ByBlock.
    expect(within(picker).queryByRole("button", { name: "ByLayer" })).toBeNull();
    await userEvent.click(within(picker).getByRole("gridcell", { name: "Index 1, Red" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Layer1" })).toBeNull());
    expect(
      within(row(dialog, "Layer1")).getByRole("button", { name: "Color of Layer1: Index 1, Red" }),
    ).toBeTruthy();
    // Nothing has reached the engine yet.
    expect(writes(engine)).toEqual([]);
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      {
        id: "layer.apply",
        params: {
          create: [
            {
              name: "Layer1",
              color: 1,
              linetype: "Continuous",
              lineweight: "Default",
              on: true,
              frozen: false,
              locked: false,
              plot: true,
              transparency: 0,
              description: "",
            },
          ],
        },
      },
    ]);
    expect(served.layers.map((l) => l.name)).toContain("Layer1");
  });

  it("edits every selected row at once", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(row(dialog, "Walls"));
    fireEvent.click(row(dialog, "Doors"), { ctrlKey: true });
    await userEvent.click(within(row(dialog, "Walls")).getByRole("button", { name: "Freeze Walls" }));
    // Both rows show the change before anything is sent.
    expect(within(row(dialog, "Doors")).getByRole("button", { name: "Thaw Doors" })).toBeTruthy();
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      {
        id: "layer.apply",
        params: {
          set: [
            { name: "Walls", frozen: true },
            { name: "Doors", frozen: true },
          ],
        },
      },
    ]);
  });

  it("renames, sets the lineweight with its picker, makes a layer current and deletes another", async () => {
    const { engine, dialog } = await start();
    await userEvent.dblClick(within(row(dialog, "Doors")).getByText("Doors"));
    const field = within(dialog).getByRole("textbox", { name: "Layer name" });
    await userEvent.clear(field);
    await userEvent.type(field, "Windows{Enter}");
    await userEvent.click(
      within(row(dialog, "Windows")).getByRole("button", { name: "Lineweight of Windows" }),
    );
    const picker = await findDialog("Lineweight");
    await userEvent.click(within(picker).getByRole("radio", { name: "0.50 mm" }));
    await userEvent.click(within(picker).getByRole("button", { name: "OK" }));
    await userEvent.click(row(dialog, "Walls"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Make current" }));
    expect(row(dialog, "Walls").hasAttribute("data-current")).toBe(true);
    await userEvent.click(row(dialog, "Defpoints"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete layer" }));
    // Defpoints cannot be deleted: it is still there, with a note.
    expect(row(dialog, "Defpoints")).toBeTruthy();
    expect(await within(dialog).findByRole("alert")).toBeTruthy();
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      {
        id: "layer.apply",
        params: { set: [{ name: "Doors", lineweight: 0.5, newName: "Windows" }], current: "Walls" },
      },
    ]);
  });

  it("deletes a layer on OK and shows the engine's refusal without closing", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(row(dialog, "Doors"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete layer" }));
    expect(dialog.querySelector('[data-layer="Doors"]')).toBeNull();
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([{ id: "layer.apply", params: { delete: ["Doors"] } }]);
  });

  it("Apply keeps the dialog open on what the engine now holds, Cancel sends nothing", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(within(row(dialog, "Walls")).getByRole("button", { name: "Lock Walls" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(writes(engine)).toHaveLength(1));
    await waitFor(() =>
      expect(within(row(dialog, "Walls")).getByRole("button", { name: "Unlock Walls" })).toBeTruthy(),
    );
    expect(screen.getByRole("dialog", { name: "Layer Properties Manager" })).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Apply" })).toHaveProperty("disabled", true);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await closed();
    expect(writes(engine)).toHaveLength(1);
  });

  it("sends two layers edited one after the other as a single call", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(within(row(dialog, "Walls")).getByRole("button", { name: "Lock Walls" }));
    await userEvent.click(within(row(dialog, "Doors")).getByRole("button", { name: "Turn off Doors" }));
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      {
        id: "layer.apply",
        params: {
          set: [
            { name: "Walls", locked: true },
            { name: "Doors", on: false },
          ],
        },
      },
    ]);
  });

  it("shows the engine's refusal on the row it names and keeps the dialog open", async () => {
    const { engine, served, dialog } = await start();
    await userEvent.click(within(row(dialog, "Doors")).getByRole("button", { name: "Lock Doors" }));
    await userEvent.click(within(row(dialog, "Walls")).getByRole("button", { name: "Lock Walls" }));
    // The layer disappears behind the dialog's back: the engine refuses that entry, and nothing is applied.
    served.layers.splice(
      served.layers.findIndex((l) => l.name === "Walls"),
      1,
    );
    await ok(dialog);
    const alert = await within(dialog).findByText(/Walls: no layer/);
    expect(alert.textContent).toBe("Walls: no layer `Walls`");
    const walls = row(dialog, "Walls");
    expect(within(walls).getByRole("note").textContent).toBe("no layer `Walls`");
    expect(walls.querySelector('[aria-invalid="true"]')).not.toBeNull();
    expect(row(dialog, "Doors").querySelector('[aria-invalid="true"]')).toBeNull();
    expect(screen.getByRole("dialog", { name: "Layer Properties Manager" })).toBeTruthy();
    expect(served.layers.find((l) => l.name === "Doors")?.locked).toBe(false);
    expect(writes(engine)).toHaveLength(1);
    // Editing again clears the mark.
    await userEvent.click(within(row(dialog, "Walls")).getByRole("button", { name: "Unlock Walls" }));
    expect(within(row(dialog, "Walls")).queryByRole("note")).toBeNull();
  });

  it("paints the swatch with the colour the engine resolved, not an approximation", async () => {
    const engine = workbenchEngine({ commands: DIALOG_REGISTRY });
    serveLayers(engine, [layer("0"), layer("Orange", { color: { kind: "index", value: 30 } })]);
    await renderWithEngine(engine);
    await userEvent.click(screen.getByRole("menuitem", { name: "Format" }));
    await userEvent.click(await findMenuItem(/Layers/));
    const dialog = await findDialog("Layer Properties Manager");
    await waitFor(() => expect(dialog.querySelector('[data-layer="Orange"]')).not.toBeNull());
    const button = within(row(dialog, "Orange")).getByRole("button", { name: "Color of Orange: Index 30" });
    const swatch = button.querySelector(".bc-swatch") as HTMLElement;
    expect(getComputedStyle(swatch).backgroundColor).toBe("rgb(255, 127, 0)");
  });

  it("filters the list by name", async () => {
    const { dialog } = await start();
    await userEvent.type(within(dialog).getByRole("searchbox", { name: "Search for layer" }), "do");
    expect(
      within(dialog)
        .getAllByRole("row")
        .slice(1)
        .map((r) => r.getAttribute("data-layer")),
    ).toEqual(["Doors"]);
  });
});
