// R-39 in the Layer Properties Manager: the colour swatch of a row opens the colour picker (a popover, not a
// dialog). A pick changes the draft of the row (and of every selected row); the engine hears about it once, in
// the single layer.apply call that OK sends. Escape closes the picker and changes nothing.
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../../test/styles.ts";
import { DIALOG_REGISTRY, writes } from "../../../../test/dialogs.ts";
import { workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, pickerLoaded, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import { layer, serveLayers } from "../../../../test/tables.ts";
import { useRecentColors } from "../pickers/recentColors.ts";

beforeEach(() => {
  resetStorage();
  useRecentColors.setState({ colors: [] });
});

const LAYERS = [
  layer("0"),
  layer("Walls", { color: { kind: "index", value: 1 } }),
  layer("Doors"),
  layer("Windows"),
];

async function start() {
  const engine = workbenchEngine({ commands: DIALOG_REGISTRY });
  serveLayers(engine, LAYERS);
  const view = await renderWithEngine(engine);
  await userEvent.click(screen.getByRole("menuitem", { name: "Format" }));
  await userEvent.click(await findMenuItem(/Layers/));
  await findDialog("Layer Properties Manager");
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  const dialog = screen.getByRole("dialog", { name: "Layer Properties Manager" });
  await waitFor(() => expect(within(dialog).getAllByRole("row").length).toBeGreaterThan(1));
  return { ...view, engine, dialog };
}

const row = (dialog: HTMLElement, name: string) => {
  const found = dialog.querySelector<HTMLElement>(`[role="row"][data-layer="${name}"]`);
  if (found === null) throw new Error(`no row for layer ${name}`);
  return found;
};

const swatch = (dialog: HTMLElement, name: string) =>
  within(row(dialog, name)).getByRole("button", { name: new RegExp(`^Color of ${name}: `) });

const picker = async (name: string) =>
  pickerLoaded(await screen.findByRole("dialog", { name: `Color of ${name}` }));

describe("Layer Manager colour swatch", () => {
  it("opens the colour picker as a popover on the row, not a dialog, without ByLayer or ByBlock", async () => {
    const { dialog } = await start();
    expect(swatch(dialog, "Walls").getAttribute("aria-label")).toBe("Color of Walls: Index 1, Red");
    await userEvent.click(swatch(dialog, "Walls"));
    const popover = await picker("Walls");
    expect(screen.queryByRole("dialog", { name: "Select Color" })).toBeNull();
    // The picker is on top of the manager, so a pointer reaches it: the element under the middle of a cell is
    // the cell (a popover below the dialog's layer would leave the manager's grid there).
    const cell = within(popover).getByRole("gridcell", { name: "Index 3, Green" });
    const box = cell.getBoundingClientRect();
    const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
    expect(hit === cell || cell.contains(hit)).toBe(true);
    expect(within(popover).queryByRole("button", { name: "ByLayer" })).toBeNull();
    expect(within(popover).queryByRole("button", { name: "ByBlock" })).toBeNull();
    expect(
      within(popover).getByRole("gridcell", { name: "Index 1, Red" }).getAttribute("aria-selected"),
    ).toBe("true");
  });

  it("a pick changes the draft at once and layer.apply carries it once, when OK is pressed", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(swatch(dialog, "Doors"));
    const popover = await picker("Doors");
    await userEvent.click(within(popover).getByRole("gridcell", { name: "Index 3, Green" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Doors" })).toBeNull());
    expect(swatch(dialog, "Doors").getAttribute("aria-label")).toBe("Color of Doors: Index 3, Green");
    // The click on the picker neither selected the row nor made the layer current.
    expect(row(dialog, "Doors").getAttribute("aria-selected")).toBe("false");
    expect(writes(engine)).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([{ id: "layer.apply", params: { set: [{ name: "Doors", color: 3 }] } }]);
  });

  it("sends a true colour as #rrggbb", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(swatch(dialog, "Windows"));
    const popover = await picker("Windows");
    await userEvent.click(within(popover).getByRole("tab", { name: "True Color" }));
    const hex = within(popover).getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "336699{Enter}");
    await waitFor(() =>
      expect(swatch(dialog, "Windows").getAttribute("aria-label")).toBe(
        "Color of Windows: Red 51, green 102, blue 153 (#336699)",
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([
      { id: "layer.apply", params: { set: [{ name: "Windows", color: "#336699" }] } },
    ]);
  });

  it("changes every selected row when the edited row is one of them", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(row(dialog, "Doors"));
    fireEvent.click(row(dialog, "Windows"), { ctrlKey: true });
    await userEvent.click(swatch(dialog, "Doors"));
    const popover = await picker("Doors");
    await userEvent.click(within(popover).getByRole("gridcell", { name: "Index 5, Blue" }));
    await waitFor(() =>
      expect(swatch(dialog, "Windows").getAttribute("aria-label")).toBe("Color of Windows: Index 5, Blue"),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([
      {
        id: "layer.apply",
        params: {
          set: [
            { name: "Doors", color: 5 },
            { name: "Windows", color: 5 },
          ],
        },
      },
    ]);
  });

  it("Escape closes only the picker: the dialog stays and nothing is changed", async () => {
    const { engine, dialog } = await start();
    await userEvent.click(swatch(dialog, "Walls"));
    const popover = await picker("Walls");
    await userEvent.click(within(popover).getByRole("tab", { name: "True Color" }));
    const hex = within(popover).getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "123456");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Walls" })).toBeNull());
    expect(screen.getByRole("dialog", { name: "Layer Properties Manager" })).toBeTruthy();
    expect(swatch(dialog, "Walls").getAttribute("aria-label")).toBe("Color of Walls: Index 1, Red");
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([]);
  });
});
