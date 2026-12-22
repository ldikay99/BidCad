// R-39: every colour swatch of the palettes is a button that opens the colour picker. A pick sends ONE engine
// command with the chosen colour; Escape (or any close without a pick) sends nothing.
import type { EntitiesSummary, JsonValue } from "@bidcad/engine-client";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { doc, IDLE, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { layer, tablesOf } from "../../../test/tables.ts";
import { useRecentColors } from "../dialogs/pickers/recentColors.ts";

beforeEach(() => {
  resetStorage();
  useRecentColors.setState({ colors: [] });
});

const BYLAYER = { kind: "byLayer" } as const;
const WALLS = layer("Walls", { color: { kind: "index", value: 1 }, linetype: "Dashed", lineweight: 25 });
const LAYERS = [layer("0"), WALLS, layer("Doors")];

function summary(color: EntitiesSummary["common"]["color"] = BYLAYER): EntitiesSummary {
  const common = {
    layer: "0",
    color,
    linetype: "ByLayer",
    lineweight: -1,
    ltscale: 1,
    rgb: "#ffffff",
    transparency: "ByLayer",
  };
  return {
    count: 1,
    missing: [],
    kinds: [{ kind: "Line", count: 1 }],
    common,
    entities: [{ handle: "101", kind: "Line", fields: {}, ...common }],
  } as EntitiesSummary;
}

const LINE: JsonValue = {
  angle: 0,
  bounds: [
    [0, 0],
    [100, 0],
  ],
  color: "ByLayer",
  geometry: { a: { x: 0, y: 0, z: 0 }, b: { x: 100, y: 0, z: 0 }, type: "line" },
  handle: "101",
  layer: "0",
  length: 100,
  linetype: "ByLayer",
  lineweight: "ByLayer",
  ltscale: 1,
  transparency: "ByLayer",
  type: "Line",
  visible: true,
};

/** A fake engine with three layers (a static table, so a colour command does not change what is shown). */
async function start(options: { selection?: string[]; current?: JsonValue } = {}) {
  const selection = options.selection ?? [];
  const engine = workbenchEngine();
  engine.handle("engine.hello", () => ({
    delta: {
      prompt: IDLE,
      running: null,
      docs: [doc(0, "Drawing1.dwg", { revision: 1 })],
      activeDoc: 0,
      selection,
    },
  }));
  engine.handle("query.tables", () => ({ value: tablesOf(LAYERS) }));
  engine.handle("query.entities", () => ({ value: summary() }));
  engine.handle("cmd.execute", ({ id, params }) => {
    const p = (params ?? {}) as { name?: string; handles?: string[] };
    if (id === "properties") {
      if (p.handles === undefined) {
        return {
          value: {
            selection: "No selection",
            color: "ByLayer",
            layer: "0",
            linetype: "ByLayer",
            linetypeScale: 1,
            lineweight: "ByLayer",
            textStyle: "Standard",
            dimStyle: "Standard",
          },
        };
      }
      return { value: { count: 1, objects: [LINE] } };
    }
    if (id === "getvar") {
      // As the engine answers: CECOLOR is an ACI number (256 ByLayer); CECOLOR_RGB is null without a true colour.
      if (p.name === "CECOLOR_RGB") return { value: { name: p.name, value: null } };
      const value = p.name === "CECOLOR" ? (options.current ?? 256) : 0;
      return { value: { name: p.name ?? "", value } };
    }
    return { value: null };
  });
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

// Without the missing-fonts check, a read that runs by itself a moment after a drawing opens.
const commands = (engine: Awaited<ReturnType<typeof start>>["engine"]) =>
  (paramsOf(engine, "cmd.execute") as { id: string }[]).filter((c) => c.id !== "fonts");

const layerRow = (name: string) => {
  const found = document.querySelector<HTMLElement>(`[role="row"][data-layer="${name}"]`);
  if (found === null) throw new Error(`no row for layer ${name}`);
  return found;
};

/** The swatch button of a layer row, by its name ("Color of Walls: Index 1, Red"). */
const swatchOf = (name: string, word = "Color of") =>
  within(layerRow(name)).getByRole("button", { name: new RegExp(`^${word} ${name}: `) });

/** The open picker (a popover named after its swatch), once the picker's own chunk has filled it. */
const picker = async (name: string) => {
  const popover = await screen.findByRole("dialog", { name: `Color of ${name}` });
  await waitFor(() => expect(popover.querySelector("[data-loading]")).toBeNull());
  return popover;
};

const paintOf = (button: HTMLElement) =>
  getComputedStyle(button.querySelector(".bc-swatch") as HTMLElement).backgroundColor;

async function openLayersPalette() {
  const grid = await screen.findByRole("grid", { name: "Layers" });
  await waitFor(() => expect(within(grid).getAllByRole("row").length).toBeGreaterThan(1));
  return grid;
}

describe("Layers palette colour swatch", () => {
  it("is a button named after the layer and its colour, painted with the colour the engine resolved", async () => {
    await start();
    await openLayersPalette();
    const walls = swatchOf("Walls");
    expect(walls.tagName).toBe("BUTTON");
    expect(walls.getAttribute("aria-label")).toBe("Color of Walls: Index 1, Red");
    expect(paintOf(walls)).toBe("rgb(255, 0, 0)");
    expect(swatchOf("0").getAttribute("aria-label")).toBe("Color of 0: Index 7, White");
  });

  it("opens the picker on click; choosing an index colour sends one layer.set and closes it", async () => {
    const { engine } = await start();
    await openLayersPalette();
    await userEvent.click(swatchOf("Walls"));
    const popover = await picker("Walls");
    // A layer's colour is an index or a true colour: ByLayer and ByBlock are not offered.
    expect(within(popover).queryByRole("button", { name: "ByLayer" })).toBeNull();
    expect(within(popover).queryByRole("button", { name: "ByBlock" })).toBeNull();
    await userEvent.click(within(popover).getByRole("gridcell", { name: "Index 3, Green" }));
    await waitFor(() =>
      expect(commands(engine)).toEqual([{ id: "layer.set", params: { name: "Walls", color: 3 } }]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Walls" })).toBeNull());
    // The click on the picker did not select the row or make the layer current.
    expect(layerRow("Walls").getAttribute("aria-selected")).toBe("false");
  });

  it("sends a true colour once, as #rrggbb", async () => {
    const { engine } = await start();
    await openLayersPalette();
    await userEvent.click(swatchOf("Doors"));
    const popover = await picker("Doors");
    await userEvent.click(within(popover).getByRole("tab", { name: "True Color" }));
    const hex = within(popover).getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "336699{Enter}");
    await waitFor(() =>
      expect(commands(engine)).toEqual([{ id: "layer.set", params: { name: "Doors", color: "#336699" } }]),
    );
  });

  it("applies nothing when the picker is closed with Escape, even after a preview", async () => {
    const { engine } = await start();
    await openLayersPalette();
    await userEvent.click(swatchOf("Walls"));
    const popover = await picker("Walls");
    await userEvent.click(within(popover).getByRole("tab", { name: "True Color" }));
    // Typing a valid colour previews it in the picker; it is not applied until Enter or blur.
    const hex = within(popover).getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "123456");
    expect(within(popover).getByText("Red 18, green 52, blue 86 (#123456)")).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Walls" })).toBeNull());
    expect(commands(engine)).toEqual([]);
    expect(swatchOf("Walls").getAttribute("aria-label")).toBe("Color of Walls: Index 1, Red");
  });

  it("is reachable from the keyboard: Space on the grid opens the picker of the selected layer", async () => {
    const { engine } = await start();
    const grid = await openLayersPalette();
    await userEvent.click(layerRow("Walls"));
    grid.focus();
    await userEvent.keyboard(" ");
    const popover = await picker("Walls");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(popover.isConnected).toBe(false));
    expect(commands(engine)).toEqual([]);
  });

  it("hands the focus back to the grid when the picker closes, so the arrow keys keep working", async () => {
    const { engine } = await start();
    const grid = await openLayersPalette();
    await userEvent.click(layerRow("Walls"));
    grid.focus();
    await userEvent.keyboard(" ");
    await picker("Walls");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Walls" })).toBeNull());
    // Not on the swatch the popover came from: the grid, where the arrows are handled.
    await waitFor(() => expect(document.activeElement).toBe(grid));
    const before = grid.getAttribute("aria-activedescendant");
    await userEvent.keyboard("{ArrowUp}");
    expect(grid.getAttribute("aria-activedescendant")).not.toBe(before);
    expect(commands(engine)).toEqual([]);
  });

  it("returns to the grid after a pick made with the mouse as well", async () => {
    await start();
    const grid = await openLayersPalette();
    await userEvent.click(swatchOf("Walls"));
    const popover = await picker("Walls");
    await userEvent.click(within(popover).getByRole("gridcell", { name: "Index 3, Green" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Walls" })).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(grid));
  });

  it("shares the recent colours between pickers, newest first", async () => {
    await start();
    await openLayersPalette();
    await userEvent.click(swatchOf("Walls"));
    let popover = await picker("Walls");
    expect(within(popover).queryByRole("group", { name: "Recent colors" })).toBeNull();
    await userEvent.click(within(popover).getByRole("gridcell", { name: "Index 3, Green" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Color of Walls" })).toBeNull());
    await userEvent.click(swatchOf("Doors"));
    popover = await picker("Doors");
    const recent = within(popover).getByRole("group", { name: "Recent colors" });
    expect(
      within(recent)
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label")),
    ).toEqual(["Index 3, Green"]);
  });
});

describe("Properties palette colour field", () => {
  const field = () =>
    within(screen.getByRole("region", { name: "Properties" })).getByRole("button", { name: /^Color: / });

  // A selection is also asked for its 3D properties: reads, which change nothing.
  const changes = (engine: Parameters<typeof commands>[0]) =>
    commands(engine).filter((c) => !/^(model3d\.|level$)/.test(c.id));

  it("with a selection: opens the picker, offers ByLayer and ByBlock and sends one properties.set", async () => {
    const { engine } = await start({ selection: ["101"] });
    await waitFor(() => expect(field().getAttribute("aria-label")).toBe("Color: ByLayer"));
    await userEvent.click(field());
    const popover = await screen.findByRole("dialog", { name: "Color" });
    expect(within(popover).getByRole("button", { name: "ByLayer" }).getAttribute("aria-pressed")).toBe(
      "true",
    );
    expect(within(popover).getByRole("button", { name: "ByBlock" })).toBeTruthy();
    await userEvent.click(within(popover).getByRole("gridcell", { name: "Index 1, Red" }));
    await waitFor(() => expect(changes(engine)).toEqual([{ id: "properties.set", params: { color: "1" } }]));
  });

  it("with a selection: ByBlock is sent by name and Escape sends nothing", async () => {
    const { engine } = await start({ selection: ["101"] });
    await waitFor(() => expect(field().getAttribute("aria-label")).toBe("Color: ByLayer"));
    await userEvent.click(field());
    let popover = await screen.findByRole("dialog", { name: "Color" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(popover.isConnected).toBe(false));
    expect(changes(engine)).toEqual([]);
    await userEvent.click(field());
    popover = await screen.findByRole("dialog", { name: "Color" });
    await userEvent.click(within(popover).getByRole("button", { name: "ByBlock" }));
    await waitFor(() =>
      expect(changes(engine)).toEqual([{ id: "properties.set", params: { color: "ByBlock" } }]),
    );
  });

  it("without a selection: the swatch is the current colour and a pick sends the color command", async () => {
    const { engine } = await start({ selection: [] });
    await waitFor(() => expect(field().getAttribute("aria-label")).toBe("Color: ByLayer"));
    await userEvent.click(field());
    const popover = await screen.findByRole("dialog", { name: "Color" });
    await userEvent.click(within(popover).getByRole("gridcell", { name: "Index 5, Blue" }));
    await waitFor(() => expect(commands(engine)).toEqual([{ id: "color", params: { color: 5 } }]));
  });
});
