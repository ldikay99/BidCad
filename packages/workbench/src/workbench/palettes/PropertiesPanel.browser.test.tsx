import type { EntitiesSummary, JsonValue } from "@bidcad/engine-client";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { doc, IDLE, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { layer, tablesOf } from "../../../test/tables.ts";

beforeEach(() => resetStorage());

const BYLAYER = { kind: "byLayer" } as const;

function summary(overrides: Partial<EntitiesSummary> = {}): EntitiesSummary {
  return {
    count: 2,
    missing: [],
    kinds: [
      { kind: "Circle", count: 1 },
      { kind: "Line", count: 1 },
    ],
    common: {
      layer: "0",
      color: BYLAYER,
      linetype: "ByLayer",
      lineweight: -1,
      ltscale: 1,
      rgb: "#ffffff",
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
        rgb: "#ffffff",
        transparency: "ByLayer",
        fields: {},
      },
      {
        handle: "101",
        kind: "Line",
        layer: "0",
        color: BYLAYER,
        linetype: "ByLayer",
        lineweight: -1,
        ltscale: 1,
        rgb: "#ffffff",
        transparency: "ByLayer",
        fields: {},
      },
    ],
    ...overrides,
  };
}

const CIRCLE: JsonValue = {
  area: 314.1592653589793,
  bounds: [
    [40, 15],
    [60, 35],
  ],
  circumference: 62.83185307179586,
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

interface Setup {
  selection?: string[];
  summary?: EntitiesSummary;
  objects?: JsonValue[];
  /** The refusal `properties.set` answers with, if any. */
  refuse?: string;
}

async function start(setup: Setup = {}) {
  const selection = setup.selection ?? ["100", "101"];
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
  engine.handle("query.tables", () => ({ value: tablesOf([layer("0"), layer("Walls")]) }));
  engine.handle("query.entities", () => ({ value: setup.summary ?? summary() }));
  const executed: Array<{ id: string; params: unknown }> = [];
  engine.handle("cmd.execute", ({ id, params }) => {
    executed.push({ id, params });
    if (id === "properties") {
      const p = (params ?? {}) as { handles?: string[] };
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
            dimStyle: "ISO-25",
            textHeight: 2.5,
          },
        };
      }
      return { value: { count: 2, objects: setup.objects ?? [CIRCLE, LINE] } };
    }
    if (id === "getvar") return { value: { name: "INSUNITS", value: 4 } };
    if (id === "properties.set") {
      if (setup.refuse !== undefined) {
        return { error: { code: "badParams", message: setup.refuse, command: id } };
      }
      return { value: { changed: selection.length } };
    }
    return undefined;
  });
  const view = await renderWithEngine(engine);
  return { ...view, engine, executed };
}

const panel = () => within(screen.getByRole("region", { name: "Properties" }));
/** What a list field shows: the text of its closed trigger. */
const shown = (label: string) => panel().getByRole("combobox", { name: label }).textContent;
/** Picks an entry of a list field (the list is the kit's own, portaled out of the panel). */
async function choose(label: string, option: string) {
  await userEvent.click(panel().getByRole("combobox", { name: label }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}
/** The colour field: a swatch button whose name ends with the colour. */
const colorField = () => panel().getByRole("button", { name: /^Color: / });
const sets = (executed: Array<{ id: string; params: unknown }>) =>
  executed.filter((c) => c.id === "properties.set").map((c) => c.params);

describe("properties palette with a selection", () => {
  it("counts the selected objects and the kinds in them", async () => {
    await start();
    expect(await panel().findByText("2 objects selected")).toBeTruthy();
    const kinds = await panel().findByRole("list", { name: "Object types" });
    expect(
      within(kinds)
        .getAllByRole("listitem")
        .map((li) => li.textContent),
    ).toEqual(["Circle (1)", "Line (1)"]);
  });

  it("shows the shared layer, colour, linetype, lineweight and scale", async () => {
    await start();
    await panel().findByRole("combobox", { name: "Layer" });
    expect(shown("Layer")).toBe("0");
    expect(colorField().getAttribute("aria-label")).toBe("Color: ByLayer");
    expect(shown("Linetype")).toBe("ByLayer");
    expect(shown("Lineweight")).toBe("ByLayer");
    expect((panel().getByLabelText("Linetype scale") as HTMLInputElement).value).toBe("1");
    expect(shown("Transparency")).toBe("ByLayer");
  });

  it("paints the colour swatch with the colour the engine resolved (ByLayer through the layer)", async () => {
    await start({
      summary: summary({
        common: {
          layer: "Walls",
          color: BYLAYER,
          linetype: "ByLayer",
          lineweight: -1,
          ltscale: 1,
          rgb: "#c8641e",
        },
      }),
    });
    await panel().findByRole("combobox", { name: "Layer" });
    const swatch = colorField().querySelector(".bc-swatch") as HTMLElement;
    expect(getComputedStyle(swatch).backgroundColor).toBe("rgb(200, 100, 30)");
  });

  it("shows no swatch where the colours differ", async () => {
    await start({
      summary: summary({
        common: { layer: "0", color: null, linetype: "ByLayer", lineweight: -1, ltscale: 1 },
      }),
    });
    await panel().findByRole("combobox", { name: "Layer" });
    // Nothing is painted for a colour that is not one colour: the swatch is the "no colour" checkerboard.
    expect(colorField().getAttribute("aria-label")).toBe("Color: Varies");
    expect(colorField().querySelector(".bc-swatch")?.hasAttribute("data-unresolved")).toBe(true);
  });

  it("shows 'Varies' where the objects differ", async () => {
    await start({
      summary: summary({
        common: { layer: null, color: null, linetype: "ByLayer", lineweight: null, ltscale: null },
      }),
      objects: [CIRCLE, { ...(LINE as object), transparency: 40 } as JsonValue],
    });
    await panel().findByRole("combobox", { name: "Layer" });
    expect(shown("Layer")).toBe("Varies");
    expect(colorField().getAttribute("aria-label")).toBe("Color: Varies");
    expect(shown("Lineweight")).toBe("Varies");
    expect(shown("Transparency")).toBe("Varies");
    const scale = panel().getByLabelText("Linetype scale") as HTMLInputElement;
    expect(scale.value).toBe("");
    expect(scale.placeholder).toBe("Varies");
    // Linetype is the same for both: no "varies" there.
    expect(shown("Linetype")).toBe("ByLayer");
  });

  it("changes a common property of the whole selection with one properties.set", async () => {
    const { executed } = await start();
    await panel().findByRole("combobox", { name: "Layer" });
    await choose("Layer", "Walls");
    await waitFor(() => expect(sets(executed)).toEqual([{ layer: "Walls" }]));
    await userEvent.click(colorField());
    await userEvent.click(await screen.findByRole("gridcell", { name: "Index 1, Red" }));
    await waitFor(() => expect(sets(executed)).toHaveLength(2));
    await choose("Lineweight", "0.25 mm");
    await choose("Transparency", "40%");
    await choose("Linetype", "Dashed");
    await waitFor(() =>
      expect(sets(executed)).toEqual([
        { layer: "Walls" },
        { color: "1" },
        { lineweight: 0.25 },
        { transparency: "40" },
        { linetype: "Dashed" },
      ]),
    );
  });

  it("sends the linetype scale as a number and refuses text before asking the engine", async () => {
    const { executed } = await start();
    const scale = (await panel().findByLabelText("Linetype scale")) as HTMLInputElement;
    await userEvent.clear(scale);
    await userEvent.type(scale, "2,5{Enter}");
    await waitFor(() => expect(sets(executed)).toEqual([{ ltscale: 2.5 }]));
    await userEvent.clear(scale);
    await userEvent.type(scale, "wide{Enter}");
    expect(await panel().findByText("Enter a number.")).toBeTruthy();
    expect(sets(executed)).toHaveLength(1);
  });

  it("shows the engine's refusal under the field and puts the old value back", async () => {
    const { executed } = await start({ refuse: "invalid parameters for `properties.set`: bad colour" });
    await panel().findByRole("combobox", { name: "Layer" });
    await userEvent.click(colorField());
    await userEvent.click(await screen.findByRole("gridcell", { name: "Index 1, Red" }));
    expect(await panel().findByText(/bad colour/)).toBeTruthy();
    expect(sets(executed)).toEqual([{ color: "1" }]);
    expect(colorField().getAttribute("aria-label")).toBe("Color: ByLayer");
  });

  it("refetches when the drawing changes (its revision moves)", async () => {
    const { engine } = await start();
    await panel().findByLabelText("Layer");
    const before = engine.callsOf("query.entities").length;
    engine.pushDelta({ docs: [doc(0, "Drawing1.dwg", { revision: 2 })] });
    await waitFor(() => expect(engine.callsOf("query.entities").length).toBeGreaterThan(before));
  });
});

describe("properties palette with one object", () => {
  const one = {
    selection: ["100"],
    summary: summary({
      count: 1,
      kinds: [{ kind: "Circle", count: 1 }],
      entities: summary().entities.slice(0, 1),
    }),
    objects: [CIRCLE],
  } satisfies Setup;

  it("shows the circle's geometry and the selected layer", async () => {
    await start(one);
    expect(await panel().findByText("1 object selected")).toBeTruthy();
    await panel().findByRole("combobox", { name: "Layer" });
    expect(shown("Layer")).toBe("0");
    expect((panel().getByLabelText("Center") as HTMLInputElement).value).toBe("50, 25");
    expect((panel().getByLabelText("Radius") as HTMLInputElement).value).toBe("10");
    expect((panel().getByLabelText("Diameter") as HTMLInputElement).value).toBe("20");
    expect((panel().getByLabelText("Area") as HTMLInputElement).value).toBe("314.159265");
    expect(panel().getByText("40, 15 – 60, 35")).toBeTruthy();
  });

  it("edits the geometry through properties.set: radius as a number, centre as text", async () => {
    const { executed } = await start(one);
    const radius = (await panel().findByLabelText("Radius")) as HTMLInputElement;
    await userEvent.clear(radius);
    await userEvent.type(radius, "12.5{Enter}");
    const center = panel().getByLabelText("Center") as HTMLInputElement;
    await userEvent.clear(center);
    await userEvent.type(center, "@3,4{Enter}");
    await waitFor(() => expect(sets(executed)).toEqual([{ radius: 12.5 }, { center: "@3,4" }]));
  });

  it("does not send a value that was not changed, and Escape drops what was typed", async () => {
    const { executed } = await start(one);
    const radius = (await panel().findByLabelText("Radius")) as HTMLInputElement;
    await userEvent.click(radius);
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("99{Escape}");
    expect(radius.value).toBe("10");
    expect(sets(executed)).toEqual([]);
  });

  it("keeps read-only values read-only", async () => {
    const { bounds: _bounds, ...rest } = LINE as Record<string, JsonValue>;
    const hatch: JsonValue = { ...rest, type: "Hatch", geometry: {} };
    await start({ selection: ["100"], summary: one.summary, objects: [hatch] });
    await panel().findByLabelText("Layer");
    expect(panel().queryByLabelText("Radius")).toBeNull();
  });
});

describe("properties palette without a selection", () => {
  it("shows the drawing's current layer, colour, linetype and units", async () => {
    const { engine } = await start({ selection: [] });
    expect(await panel().findByText("0 objects selected")).toBeTruthy();
    expect(await panel().findByText("Current layer")).toBeTruthy();
    expect(panel().getByText("Millimeters")).toBeTruthy();
    expect(panel().getByText("ISO-25")).toBeTruthy();
    expect(paramsOf(engine, "cmd.execute")).toEqual([]); // reading changes nothing
    expect(engine.callsOf("query.entities")).toHaveLength(0);
  });
});
