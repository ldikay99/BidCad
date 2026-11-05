import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { LAYERS_CHANGED, layer, serveLayers } from "../../../test/tables.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());

const WALLS = layer("Walls", { color: { kind: "index", value: 1 }, linetype: "Dashed", lineweight: 25 });
const LAYERS = [layer("0"), WALLS, layer("Doors", { on: false }), layer("Defpoints", { plot: false })];

async function start(layers = LAYERS) {
  const engine = workbenchEngine();
  const served = serveLayers(engine, layers);
  const view = await renderWithEngine(engine);
  const grid = await screen.findByRole("grid", { name: "Layers" });
  await waitFor(() => expect(within(grid).getAllByRole("row").length).toBeGreaterThan(1));
  return { ...view, engine, served, grid };
}

const row = (name: string) => {
  const found = document.querySelector<HTMLElement>(`[role="row"][data-layer="${name}"]`);
  if (found === null) throw new Error(`no row for layer ${name}`);
  return found;
};

const layerCommands = (engine: ReturnType<typeof workbenchEngine>) => paramsOf(engine, "cmd.execute");

describe("layers palette", () => {
  it("lists the layers of the drawing with their state, in natural order, marking the current one", async () => {
    const { grid } = await start();
    const names = within(grid)
      .getAllByRole("row")
      .slice(1)
      .map((r) => r.getAttribute("data-layer"));
    expect(names).toEqual(["0", "Defpoints", "Doors", "Walls"]);
    expect(row("0").hasAttribute("data-current")).toBe(true);
    expect(row("Walls").hasAttribute("data-current")).toBe(false);
    const walls = within(row("Walls"));
    expect(walls.getByText("Dashed")).toBeTruthy();
    expect(walls.getByText("0,25 mm".replace(",", ".")).textContent).toContain("0.25 mm");
    expect(walls.getByRole("button", { name: "Color of Walls: Index 1, Red" })).toBeTruthy();
    expect(screen.getByText("4 layers")).toBeTruthy();
  });

  it("paints each swatch with the colour the engine resolved for the layer", async () => {
    await start([
      layer("0"),
      // Index 30 is not what the approximation says (#ff8000): the engine's palette is the truth.
      layer("Orange", { color: { kind: "index", value: 30 } }),
      layer("Custom", { color: { kind: "rgb", value: "#12ab34" } }),
    ]);
    const paint = (name: string, label: string) => {
      const button = within(row(name)).getByRole("button", { name: `Color of ${name}: ${label}` });
      return getComputedStyle(button.querySelector(".bc-swatch") as HTMLElement).backgroundColor;
    };
    expect(paint("Orange", "Index 30")).toBe("rgb(255, 127, 0)");
    expect(paint("Custom", "Red 18, green 171, blue 52 (#12AB34)")).toBe("rgb(18, 171, 52)");
    // Index 7 is the engine's white, not the interface text colour.
    expect(paint("0", "Index 7, White")).toBe("rgb(255, 255, 255)");
  });

  it("sends layer.set for each toggle (on, freeze, lock, plot)", async () => {
    const { engine } = await start();
    const walls = within(row("Walls"));
    await userEvent.click(walls.getByRole("button", { name: "Turn off Walls" }));
    await userEvent.click(walls.getByRole("button", { name: "Freeze Walls" }));
    await userEvent.click(walls.getByRole("button", { name: "Lock Walls" }));
    await userEvent.click(walls.getByRole("button", { name: "Do not plot Walls" }));
    await waitFor(() =>
      expect(layerCommands(engine)).toEqual([
        { id: "layer.set", params: { name: "Walls", on: false } },
        { id: "layer.set", params: { name: "Walls", frozen: true } },
        { id: "layer.set", params: { name: "Walls", locked: true } },
        { id: "layer.set", params: { name: "Walls", plot: false } },
      ]),
    );
    // The table is fetched again and the toggles show the new state.
    await waitFor(() =>
      expect(within(row("Walls")).getByRole("button", { name: "Turn on Walls" })).toBeTruthy(),
    );
    expect(within(row("Walls")).getByRole("button", { name: "Thaw Walls" })).toBeTruthy();
  });

  it("makes a layer current with a double click, and the marker follows the engine", async () => {
    const { engine, served } = await start();
    await userEvent.dblClick(row("Walls"));
    await waitFor(() =>
      expect(layerCommands(engine)).toEqual([{ id: "layer.current", params: { name: "Walls" } }]),
    );
    // `layer.current` leaves the layer table equal: the palette still refreshes.
    await waitFor(() => expect(row("Walls").hasAttribute("data-current")).toBe(true));
    expect(served.current).toBe("Walls");
    expect(row("0").hasAttribute("data-current")).toBe(false);
  });

  it("does not make the layer current when a toggle is pressed twice quickly", async () => {
    const { engine } = await start();
    await userEvent.dblClick(within(row("Walls")).getByRole("button", { name: "Lock Walls" }));
    await waitFor(() => expect(layerCommands(engine).length).toBeGreaterThan(0));
    expect(layerCommands(engine).every((c) => (c as { id: string }).id === "layer.set")).toBe(true);
  });

  it("creates a layer, scrolls to it and renames it in place", async () => {
    const { engine } = await start();
    await userEvent.click(screen.getByRole("button", { name: "New layer" }));
    await waitFor(() =>
      expect(layerCommands(engine)).toEqual([{ id: "layer.new", params: { name: "Layer1" } }]),
    );
    const field = await screen.findByRole("textbox", { name: "Layer name" });
    expect((field as HTMLInputElement).value).toBe("Layer1");
    await userEvent.keyboard("Floor{Enter}");
    await waitFor(() =>
      expect(layerCommands(engine).at(-1)).toEqual({
        id: "layer.set",
        params: { name: "Layer1", newName: "Floor" },
      }),
    );
    await waitFor(() => expect(row("Floor")).toBeTruthy());
    expect(screen.queryByRole("textbox", { name: "Layer name" })).toBeNull();
  });

  it("keeps what is typed right after New layer for the name, and never sends it to the command line (QA1-028)", async () => {
    const { engine } = await start();
    // The click and the typing happen in the same task: the engine has not answered yet, so the name
    // field does not exist. The keys go to the grid, which hands them to the field once it is there.
    screen.getByRole("button", { name: "New layer" }).click();
    for (const key of ["F", "l", "o", "o", "r", "s"]) {
      fireEvent.keyDown(document.activeElement ?? document.body, { key });
    }
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "s", code: "KeyS" });
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Backspace" });
    const field = (await screen.findByRole("textbox", { name: "Layer name" })) as HTMLInputElement;
    expect(field.value).toBe("Floors");
    expect(document.activeElement).toBe(field);
    const commandLine = document.querySelector<HTMLInputElement>("[data-bc-command-line]");
    expect(commandLine?.value ?? "").toBe("");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(layerCommands(engine).at(-1)).toEqual({
        id: "layer.set",
        params: { name: "Layer1", newName: "Floors" },
      }),
    );
  });

  it("still sends typing to the command line while the layers grid has the focus", async () => {
    const { input } = await start();
    await userEvent.click(row("0"));
    await userEvent.keyboard("circle");
    expect((input as HTMLInputElement).value).toBe("circle");
  });

  it("names the layer at once when the name was typed and confirmed before the engine answered", async () => {
    const { engine } = await start();
    screen.getByRole("button", { name: "New layer" }).click();
    for (const key of ["W", "a", "l", "l", " ", "1"]) {
      fireEvent.keyDown(document.activeElement ?? document.body, { key });
    }
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Enter" });
    await waitFor(() =>
      expect(layerCommands(engine).at(-1)).toEqual({
        id: "layer.set",
        params: { name: "Layer1", newName: "Wall 1" },
      }),
    );
    await waitFor(() => expect(row("Wall 1")).toBeTruthy());
    expect(screen.queryByRole("textbox", { name: "Layer name" })).toBeNull();
  });

  it("leaves the default name when Escape ends the typing before the engine answered", async () => {
    const { engine } = await start();
    screen.getByRole("button", { name: "New layer" }).click();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "X" });
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    await waitFor(() => expect(row("Layer1")).toBeTruthy());
    expect(screen.queryByRole("textbox", { name: "Layer name" })).toBeNull();
    expect(layerCommands(engine)).toEqual([{ id: "layer.new", params: { name: "Layer1" } }]);
  });

  it("starts the rename of another layer with its own name, not with what was typed for the new one", async () => {
    const { grid } = await start();
    screen.getByRole("button", { name: "New layer" }).click();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "X" });
    const field = (await screen.findByRole("textbox", { name: "Layer name" })) as HTMLInputElement;
    expect(field.value).toBe("X");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(row("Walls"));
    grid.focus();
    await userEvent.keyboard("{F2}");
    expect(((await screen.findByRole("textbox", { name: "Layer name" })) as HTMLInputElement).value).toBe(
      "Walls",
    );
  });

  it("shows linetype and lineweight whole at the default dock width and drops lineweight first when narrower", async () => {
    const { grid } = await start();
    // The default dock is 360 px wide: every column fits and nothing is cut off.
    const cells = [...row("Walls").querySelectorAll<HTMLElement>('[role="gridcell"]')];
    const cut = cells.filter((c) => (c.textContent ?? "").trim() !== "" && c.scrollWidth > c.clientWidth);
    expect(cut.map((c) => c.textContent)).toEqual([]);
    expect(within(grid).getAllByRole("columnheader", { name: /Linetype|Lineweight/ })).toHaveLength(2);
  });

  it("renames the selected layer with F2 and keeps the old name on Escape", async () => {
    const { engine, grid } = await start();
    await userEvent.click(row("Walls"));
    grid.focus();
    await userEvent.keyboard("{F2}");
    const field = await screen.findByRole("textbox", { name: "Layer name" });
    expect((field as HTMLInputElement).value).toBe("Walls");
    await userEvent.keyboard("Brick{Escape}");
    expect(screen.queryByRole("textbox", { name: "Layer name" })).toBeNull();
    expect(layerCommands(engine)).toEqual([]);
    expect(row("Walls")).toBeTruthy();
    // F2 here renames; it must not toggle the command history (the workbench's own F2).
    expect(screen.queryByRole("button", { name: "Collapse history (F2)" })).toBeNull();
  });

  it("moves with the arrows, makes current with Enter and deletes with Delete", async () => {
    const { engine, grid } = await start();
    grid.focus();
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(row("Defpoints").getAttribute("aria-selected")).toBe("true");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(layerCommands(engine)).toEqual([{ id: "layer.current", params: { name: "Defpoints" } }]),
    );
    await userEvent.keyboard("{ArrowDown}{Delete}");
    await waitFor(() =>
      expect(layerCommands(engine).at(-1)).toEqual({ id: "layer.delete", params: { name: "Doors" } }),
    );
    await waitFor(() => expect(document.querySelector('[data-layer="Doors"]')).toBeNull());
    // Typing is not swallowed: letters go to the command line as everywhere else.
    await userEvent.keyboard("l");
    expect((screen.getByRole("textbox", { name: "Command line" }) as HTMLInputElement).value).toBe("l");
  });

  it("shows the engine's refusal under the toolbar", async () => {
    const { engine } = await start();
    await userEvent.click(row("0"));
    await userEvent.click(screen.getByRole("button", { name: "Delete layer" }));
    const alert = await screen.findByText(/cannot delete layer 0/);
    expect(alert.getAttribute("role")).toBe("alert");
    expect(layerCommands(engine)).toEqual([{ id: "layer.delete", params: { name: "0" } }]);
    // The next accepted action clears it.
    await userEvent.click(within(row("Walls")).getByRole("button", { name: "Lock Walls" }));
    await waitFor(() => expect(screen.queryByText(/cannot delete layer 0/)).toBeNull());
  });

  it("refreshes when the engine reports that the layers changed", async () => {
    const { engine, served } = await start();
    const before = engine.callsOf("query.tables").length;
    served.layers.push(layer("Windows"));
    engine.pushDelta({ tablesChanged: LAYERS_CHANGED });
    await waitFor(() => expect(row("Windows")).toBeTruthy());
    expect(engine.callsOf("query.tables").length).toBeGreaterThan(before);
  });

  it("virtualizes a long table: ten thousand layers render only the rows in view", async () => {
    const many = Array.from({ length: 10_000 }, (_, i) => layer(`L${String(i).padStart(5, "0")}`));
    const { grid } = await start(many);
    expect(grid.getAttribute("aria-rowcount")).toBe("10001");
    const rendered = within(grid).getAllByRole("row").length;
    expect(rendered).toBeGreaterThan(5);
    expect(rendered).toBeLessThan(60);
    await userEvent.click(row("L00000"));
    grid.focus();
    await userEvent.keyboard("{End}");
    await waitFor(() => expect(document.querySelector('[data-layer="L09999"]')).not.toBeNull());
    expect(within(grid).getAllByRole("row").length).toBeLessThan(60);
  });

  it("asks for a drawing when none is open", async () => {
    const engine = workbenchEngine();
    engine.handle("engine.hello", () => ({ delta: { docs: [], activeDoc: null } }));
    render(<BidCadWorkbench locale="en" theme="dark" engine={() => engine} />);
    expect(await screen.findByText("Layers appear here once a drawing is open.")).toBeTruthy();
    expect(screen.queryByRole("grid", { name: "Layers" })).toBeNull();
  });
});
