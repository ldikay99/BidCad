import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { layer, serveLayers } from "../../../test/tables.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";
import { LAYERS_VIEW_KEY } from "./layers/viewState.ts";

beforeEach(() => {
  resetStorage();
  localStorage.removeItem(LAYERS_VIEW_KEY);
});

const HOUSE = [
  layer("0"),
  layer("A-DOOR"),
  layer("A-WALL"),
  layer("E-LITE"),
  layer("E-POWR", { on: false }),
  layer("P-FIXT"),
];

async function start(layers = HOUSE) {
  const engine = workbenchEngine();
  const served = serveLayers(engine, layers);
  const view = await renderWithEngine(engine);
  const grid = await screen.findByRole("treegrid", { name: "Layers" });
  await waitFor(() => expect(within(grid).getAllByRole("row").length).toBeGreaterThan(1));
  return { ...view, engine, served, grid };
}

const find = (selector: string) => {
  const found = document.querySelector<HTMLElement>(selector);
  if (found === null) throw new Error(`nothing matches ${selector}`);
  return found;
};
const row = (name: string) => find(`[role="row"][data-layer="${name}"]`);
const group = (key: string) => find(`[role="row"][data-group="${key}"]`);
const commands = (engine: ReturnType<typeof workbenchEngine>) =>
  (paramsOf(engine, "cmd.execute") as { id: string; params: unknown }[]).filter((c) =>
    c.id.startsWith("layer"),
  );
/** The row itself, clear of its switches: the name cell. */
const nameOf = (element: HTMLElement) => within(element).getAllByRole("gridcell")[1] as HTMLElement;
const layerRows = () =>
  [...document.querySelectorAll('[role="row"][data-layer]')].map((r) => r.getAttribute("data-layer"));
const open = async (key: string) => userEvent.click(nameOf(group(key)));

describe("layers in groups", () => {
  it("lists the groups of the names, with their counts, and opens one on a click", async () => {
    await start();
    const groups = [...document.querySelectorAll('[role="row"][data-group]')].map((r) =>
      r.getAttribute("data-group"),
    );
    expect(groups).toEqual(["architecture", "electrical", "plumbing", "other"]);
    expect(within(group("electrical")).getByText("Electrical")).toBeTruthy();
    expect(within(group("electrical")).getByText("2 layers")).toBeTruthy();
    // A drawing this small starts with its groups open.
    expect(layerRows()).toEqual(["A-DOOR", "A-WALL", "E-LITE", "E-POWR", "P-FIXT", "0"]);
    await open("electrical");
    expect(group("electrical").getAttribute("aria-expanded")).toBe("false");
    expect(layerRows()).not.toContain("E-LITE");
    expect(localStorage.getItem(LAYERS_VIEW_KEY)).toContain('"electrical":false');
  });

  it("starts with the groups closed in a drawing with many layers", async () => {
    await start([layer("0"), ...Array.from({ length: 40 }, (_, i) => layer(`A-${i}`)), layer("E-1")]);
    expect(layerRows()).toEqual([]);
    expect(group("architecture").getAttribute("aria-expanded")).toBe("false");
  });

  it("changes a whole group with one layer.apply, showing a mixed state", async () => {
    const { engine } = await start();
    const electrical = within(group("electrical"));
    const lamp = electrical.getByRole("button", { name: "Turn on all layers in Electrical (some are off)" });
    expect(lamp.getAttribute("data-state")).toBe("mixed");
    await userEvent.click(lamp);
    await waitFor(() =>
      expect(commands(engine)).toEqual([
        { id: "layer.apply", params: { set: [{ name: "E-POWR", on: true }] } },
      ]),
    );
    await waitFor(() =>
      expect(
        within(group("electrical"))
          .getByRole("button", { name: "Turn off all layers in Electrical" })
          .getAttribute("data-state"),
      ).toBe("on"),
    );
  });

  it("remembers the plain list", async () => {
    const { view } = await start();
    await userEvent.click(screen.getByRole("button", { name: "List" }));
    expect(screen.getByRole("grid", { name: "Layers" })).toBeTruthy();
    expect(document.querySelector("[data-group]")).toBeNull();
    expect(screen.getByRole("button", { name: "List" }).getAttribute("aria-pressed")).toBe("true");
    view.unmount();
    const engine = workbenchEngine();
    serveLayers(engine, HOUSE);
    await renderWithEngine(engine);
    expect(await screen.findByRole("grid", { name: "Layers" })).toBeTruthy();
  });
});

describe("in a language with longer words", () => {
  it("keeps the column names on one line and abbreviates the default lineweight", async () => {
    const engine = workbenchEngine();
    serveLayers(engine, [layer("0"), layer("Walls")]);
    // `renderWithEngine` waits for English names, so the Spanish workbench is rendered here.
    render(
      <div style={{ height: "700px", display: "flex" }}>
        <BidCadWorkbench locale="es" theme="dark" engine={() => engine} />
      </div>,
    );
    const grid = await screen.findByRole("grid", { name: "Capas" }, { timeout: 15_000 });
    await waitFor(() => expect(within(grid).getAllByRole("row").length).toBeGreaterThan(1));
    for (const full of ["Tipo de línea", "Grosor de línea"]) {
      const header = within(grid).getByRole("columnheader", { name: full });
      expect(header.scrollHeight).toBeLessThanOrEqual(24);
    }
    const short = within(row("Walls")).getByText("Predet.");
    expect(short.parentElement?.scrollWidth).toBeLessThanOrEqual(short.parentElement?.clientWidth ?? 0);
    expect(within(row("Walls")).getByText("Predeterminado").className).toContain("sr-only");
  });
});

describe("searching layers", () => {
  it("filters as you type, also by group name, and hides or shows what was found", async () => {
    const { engine } = await start();
    const search = screen.getByRole("textbox", { name: "Search layers" });
    await userEvent.type(search, "electr");
    expect(layerRows()).toEqual(["E-LITE", "E-POWR"]);
    expect(screen.getByText("2 found", { selector: "[role=status]" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Hide" }));
    await waitFor(() =>
      expect(commands(engine).at(-1)).toEqual({
        id: "layer.apply",
        params: { set: [{ name: "E-LITE", on: false }] },
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Show" }));
    await waitFor(() =>
      expect(commands(engine).at(-1)).toEqual({
        id: "layer.apply",
        params: {
          set: [
            { name: "E-LITE", on: true },
            { name: "E-POWR", on: true },
          ],
        },
      }),
    );
    await userEvent.click(search);
    await userEvent.keyboard("{Escape}");
    expect((search as HTMLInputElement).value).toBe("");
    expect(layerRows()).toContain("A-WALL");
  });

  it("says when nothing matches", async () => {
    await start();
    await userEvent.type(screen.getByRole("textbox", { name: "Search layers" }), "zzz");
    expect(screen.getByText("No layer matches the search.")).toBeTruthy();
  });
});

describe("selecting several layers", () => {
  it("takes Ctrl and Shift clicks, and a switch on one of them changes them all", async () => {
    const { engine } = await start();
    const user = userEvent.setup();
    await user.click(nameOf(row("A-DOOR")));
    await user.keyboard("{Shift>}");
    await user.click(nameOf(row("E-LITE")));
    await user.keyboard("{/Shift}{Control>}");
    await user.click(nameOf(row("P-FIXT")));
    await user.keyboard("{/Control}");
    expect(screen.getByText("4 selected")).toBeTruthy();
    await user.click(within(row("A-WALL")).getByRole("button", { name: "Lock A-WALL" }));
    await waitFor(() =>
      expect(commands(engine).at(-1)).toEqual({
        id: "layer.apply",
        params: { set: ["A-DOOR", "A-WALL", "E-LITE", "P-FIXT"].map((name) => ({ name, locked: true })) },
      }),
    );
    await user.click(screen.getByRole("button", { name: "Clear selection" }));
    expect(screen.queryByText("4 selected")).toBeNull();
  });

  it("keeps only the chosen ones, in one call that also moves the current layer", async () => {
    const { engine } = await start();
    await userEvent.click(nameOf(row("A-WALL")));
    await userEvent.click(screen.getByRole("button", { name: "Only these" }));
    await waitFor(() =>
      expect(commands(engine)).toEqual([
        {
          id: "layer.apply",
          params: {
            set: ["A-DOOR", "E-LITE", "0", "P-FIXT"]
              .sort((a, b) => a.localeCompare(b, "en", { numeric: true }))
              .map((name) => ({ name, on: false })),
            current: "A-WALL",
          },
        },
      ]),
    );
  });

  it("selects by a long press with a finger, then by tapping", async () => {
    await start();
    const press = (element: HTMLElement) =>
      fireEvent.pointerDown(element, {
        pointerType: "touch",
        pointerId: 7,
        clientX: 10,
        clientY: 10,
        button: 0,
      });
    press(nameOf(row("A-DOOR")));
    await act(() => new Promise((resolve) => setTimeout(resolve, 600)));
    expect(screen.getByText("1 selected")).toBeTruthy();
    fireEvent.pointerUp(window, { pointerType: "touch", pointerId: 7 });
    fireEvent.click(nameOf(row("A-DOOR")));
    // The click that ends the long press is not a tap.
    expect(screen.getByText("1 selected")).toBeTruthy();
    press(nameOf(row("E-LITE")));
    fireEvent.pointerUp(window, { pointerType: "touch", pointerId: 7 });
    fireEvent.click(nameOf(row("E-LITE")));
    expect(screen.getByText("2 selected")).toBeTruthy();
  });

  it("sets every switch a drag passes over, in one call", async () => {
    const { engine } = await start();
    const from = within(row("A-DOOR")).getByRole("button", { name: "Turn off A-DOOR" });
    const to = row("E-LITE").getBoundingClientRect();
    const box = from.getBoundingClientRect();
    const at = (y: number) => ({ pointerId: 3, button: 0, clientX: box.x + 4, clientY: y });
    fireEvent.pointerDown(from, at(box.y + 4));
    fireEvent.pointerMove(window, at(to.y + to.height / 2));
    // The rows passed over already look as they will.
    expect(within(row("A-WALL")).getByRole("button", { name: "Turn on A-WALL" })).toBeTruthy();
    fireEvent.pointerUp(window, at(to.y + to.height / 2));
    fireEvent.click(from);
    await waitFor(() =>
      expect(commands(engine)).toEqual([
        {
          id: "layer.apply",
          params: { set: ["A-DOOR", "A-WALL", "E-LITE"].map((name) => ({ name, on: false })) },
        },
      ]),
    );
  });

  it("is all reachable from the keyboard", async () => {
    const { engine, grid } = await start();
    grid.focus();
    await userEvent.keyboard("{Home}");
    expect(grid.getAttribute("aria-activedescendant")).toBe(group("architecture").id);
    await userEvent.keyboard("{ArrowLeft}");
    expect(group("architecture").getAttribute("aria-expanded")).toBe("false");
    await userEvent.keyboard("{ArrowRight}");
    expect(group("architecture").getAttribute("aria-expanded")).toBe("true");
    // Into the switches of the group, and press one.
    await userEvent.keyboard("{ArrowRight}{Enter}");
    await waitFor(() =>
      expect(commands(engine).at(-1)).toEqual({
        id: "layer.apply",
        params: { set: ["A-DOOR", "A-WALL"].map((name) => ({ name, on: false })) },
      }),
    );
    await userEvent.keyboard("{Escape}{ArrowDown}{Shift>}{ArrowDown}{/Shift}");
    expect(screen.getByText("2 selected")).toBeTruthy();
    await userEvent.keyboard("{Control>}a{/Control}");
    expect(screen.getByText("6 selected")).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByText("6 selected")).toBeNull();
  });
});

describe("quick actions and saved views", () => {
  it("shows all and inverts with one call each", async () => {
    const { engine } = await start();
    await userEvent.click(screen.getByRole("button", { name: "Show all" }));
    await waitFor(() =>
      expect(commands(engine).at(-1)).toEqual({
        id: "layer.apply",
        params: { set: [{ name: "E-POWR", on: true }] },
      }),
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Show all" })).toHaveProperty("disabled", true),
    );
    await userEvent.click(screen.getByRole("button", { name: "Invert" }));
    await waitFor(() =>
      expect((commands(engine).at(-1)?.params as { set?: unknown[] } | undefined)?.set).toHaveLength(6),
    );
  });

  it("starts the engine's picking commands from the drawing", async () => {
    const { engine } = await start();
    await userEvent.click(screen.getByRole("button", { name: "Pick in the drawing" }));
    await userEvent.click(await screen.findByRole("button", { name: "Hide the layer of an object" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "layoff" }]));
    await userEvent.click(screen.getByRole("button", { name: "Pick in the drawing" }));
    await userEvent.click(await screen.findByRole("button", { name: "Only the layer of an object" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start").at(-1)).toEqual({ name: "layiso" }));
  });

  it("applies a ready-made view in one call", async () => {
    const { engine } = await start();
    await userEvent.click(screen.getByRole("button", { name: "Views" }));
    await userEvent.click(await screen.findByRole("button", { name: /^Electrical/ }));
    await waitFor(() =>
      expect(commands(engine).filter((c) => c.id === "layer.apply")).toEqual([
        {
          id: "layer.apply",
          params: {
            set: [
              { name: "E-POWR", on: true },
              { name: "P-FIXT", on: false },
            ],
          },
        },
      ]),
    );
  });

  it("saves, applies and deletes the drawing's layer states through the engine", async () => {
    const { engine } = await start();
    const saved = ["Survey"];
    engine.handle("cmd.execute", ({ id, params }) => {
      const name = (params as { name?: string } | null)?.name ?? "";
      if (id === "layerstate.list") return { value: { states: saved.map((n) => ({ name: n, layers: 6 })) } };
      if (id === "layerstate.save") saved.push(name);
      if (id === "layerstate.delete") saved.splice(saved.indexOf(name), 1);
      return { value: null };
    });
    const openViews = () => userEvent.click(screen.getByRole("button", { name: "Views" }));
    await openViews();
    await userEvent.type(await screen.findByRole("textbox", { name: "Name of the view to save" }), "Mine");
    await userEvent.click(screen.getByRole("button", { name: "Save current" }));
    await screen.findByRole("button", { name: "Delete view Mine" });
    await userEvent.click(screen.getByRole("button", { name: "Delete view Survey" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Delete view Survey" })).toBeNull());
    await userEvent.click(screen.getByRole("button", { name: "Mine" }));
    await waitFor(() =>
      expect(commands(engine).filter((c) => c.id !== "layerstate.list")).toEqual([
        { id: "layerstate.save", params: { name: "Mine" } },
        { id: "layerstate.delete", params: { name: "Survey" } },
        { id: "layerstate.restore", params: { name: "Mine" } },
      ]),
    );
  });
});

describe("a drawing with 5,000 layers", () => {
  it("renders only the rows in view, and opens a big group without delay", async () => {
    const many = [
      layer("0"),
      ...Array.from({ length: 2500 }, (_, i) => layer(`A-${i}`)),
      ...Array.from({ length: 2499 }, (_, i) => layer(`E-${i}`)),
    ];
    await start(many);
    expect(document.querySelectorAll("[data-group]")).toHaveLength(3);
    const before = performance.now();
    await open("architecture");
    expect(performance.now() - before).toBeLessThan(1000);
    expect(layerRows().length).toBeGreaterThan(5);
    expect(layerRows().length).toBeLessThan(60);
    const typed = performance.now();
    await userEvent.type(screen.getByRole("textbox", { name: "Search layers" }), "E-24");
    // A wide limit: it must catch all 5,000 rows being built at every key, not a busy computer.
    expect(performance.now() - typed).toBeLessThan(6000);
    expect(layerRows().length).toBeLessThan(60);
  });
});
