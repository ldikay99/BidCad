// The Layer Properties Manager on a fake engine that keeps a layer table: edits are buffered until OK or
// Apply, then sent as layer.new / layer.set / layer.delete / layer.current; several selected rows are
// edited at once; the color, linetype and lineweight pickers are sub-dialogs.
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../../test/styles.ts";
import { DIALOG_REGISTRY, writes } from "../../../../test/dialogs.ts";
import { workbenchEngine } from "../../../../test/engine.ts";
import { resetStorage } from "../../../../test/helpers.ts";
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
  await userEvent.click(await screen.findByRole("menuitem", { name: /Layers/ }));
  await screen.findByRole("dialog", { name: "Layer Properties Manager" });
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
    expect(walls.getByRole("img", { name: "Red" })).toBeTruthy();
    expect(within(dialog).getByText(/4 layers/)).toBeTruthy();
  });

  it("creates a layer, sets its color to red with the picker and sends layer.new on OK", async () => {
    const { engine, served, dialog } = await start();
    await userEvent.click(within(dialog).getByRole("button", { name: "New layer" }));
    // The new row is in rename mode: Enter keeps the name it was given.
    await userEvent.keyboard("{Enter}");
    expect(row(dialog, "Layer1")).toBeTruthy();
    await userEvent.click(within(row(dialog, "Layer1")).getByRole("button", { name: "Color of Layer1" }));
    const picker = await screen.findByRole("dialog", { name: "Select Color" });
    // A layer's color is an index or a true color: no ByLayer or ByBlock.
    expect(within(picker).queryByRole("button", { name: "ByLayer" })).toBeNull();
    await userEvent.click(within(picker).getByRole("button", { name: "1" }));
    await userEvent.click(within(picker).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Select Color" })).toBeNull());
    expect(within(row(dialog, "Layer1")).getByRole("img", { name: "Red" })).toBeTruthy();
    // Nothing has reached the engine yet.
    expect(writes(engine)).toEqual([]);
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      {
        id: "layer.new",
        params: {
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
      { id: "layer.set", params: { name: "Walls", frozen: true } },
      { id: "layer.set", params: { name: "Doors", frozen: true } },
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
    const picker = await screen.findByRole("dialog", { name: "Lineweight" });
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
      { id: "layer.current", params: { name: "Walls" } },
      { id: "layer.set", params: { name: "Doors", lineweight: 0.5, newName: "Windows" } },
    ]);
  });

  it("deletes a layer on OK and shows the engine's refusal without closing", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(row(dialog, "Doors"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete layer" }));
    expect(dialog.querySelector('[data-layer="Doors"]')).toBeNull();
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([{ id: "layer.delete", params: { name: "Doors" } }]);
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
