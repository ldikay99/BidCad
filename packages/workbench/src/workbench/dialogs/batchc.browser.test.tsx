// The batch C dialogs on a fake engine: Parameters Manager, Constraint Settings, QuickCalc, External References,
// View Manager and Viewports. What they send is checked here; e2e/specs/dialogs-batch-c.spec.ts runs them on the
// real engine.
import type { JsonValue } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { clickCanvas, closed, openFromMenu, serveCursor } from "../../../test/batchb.ts";
import { serveCommands } from "../../../test/dialogs.ts";
import { command, workbenchEngine } from "../../../test/engine.ts";
import { findDialog as findFrame, resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";

const REGISTRY = [
  command("parameters", "Parameters Manager", {
    menu: ["Tools", "Parametric", "Parameters Manager"],
    aliases: ["par"],
    interactive: false,
  }),
  command("constraintsettings", "Constraint Settings", {
    menu: ["Tools", "Parametric", "Constraint Settings"],
    aliases: ["csettings"],
    interactive: false,
  }),
  command("cal", "QuickCalc", { menu: ["Tools", "Inquiry", "Quick"], aliases: ["quickcalc", "qc"] }),
  command("xref", "Reference Manager", {
    menu: ["Window", "Reference Manager"],
    aliases: ["xr"],
    interactive: false,
  }),
  command("xattach", "DWG Reference...", { menu: ["Insert", "DWG Reference..."], aliases: ["xa"] }),
  command("view", "Named Views...", { menu: ["View", "Named Views..."], aliases: ["v"] }),
  command("vports", "New Viewports...", { menu: ["View", "Viewports", "New Viewports..."] }),
  command("line", "Line", { aliases: ["l"] }),
];

beforeEach(() => resetStorage());

/** The dialog once the engine has answered with its values (the frame is built again at that point). */
async function findDialog(name: string): Promise<HTMLElement> {
  await findFrame(name);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  return screen.getByRole("dialog", { name });
}

async function start(handlers: Record<string, (params: JsonValue) => JsonValue | { refuse: string }>) {
  const engine = workbenchEngine({ commands: REGISTRY });
  serveCommands(engine, handlers);
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

/** The commands the test caused, in order (reads of the dialogs excluded by `keep`). */
function calls(engine: FakeEngine, keep: (id: string, params: Record<string, JsonValue>) => boolean) {
  return engine
    .callsOf("cmd.execute")
    .map((c) => c.params as { id: string; params: Record<string, JsonValue> })
    .filter((c) => keep(c.id, c.params ?? {}))
    .map((c) => ({ id: c.id, params: c.params }));
}

describe("Parameters Manager", () => {
  const rows = [
    {
      name: "d1",
      expr: "width/2",
      value: 5,
      error: null,
      kind: "dimensional",
      constraint: 1,
      description: "Aligned",
    },
    { name: "width", expr: "10", value: 10, error: null, kind: "user", constraint: null, description: "" },
  ];

  it("lists the parameters with their values and sends one command per change", async () => {
    const { engine, input } = await start({
      parameters: (p) => {
        const params = p as Record<string, JsonValue>;
        if (params.expr === "bad(") return { refuse: "parameter `width`: unexpected `(`" };
        return { parameters: rows, message: "" };
      },
    });
    await userEvent.type(input, "par{Enter}");
    const dialog = await findDialog("Parameters Manager");
    await waitFor(() => expect(within(dialog).getByLabelText("Value of d1").textContent).toBe("5"));
    assertNoNativeControls(dialog);
    // A dimensional parameter has no Delete button; a user one has.
    expect(within(dialog).queryByRole("button", { name: "Delete d1" })).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Delete width" })).toBeTruthy();

    // A refusal of the engine is shown and the dialog stays.
    const expr = within(dialog).getByRole("textbox", { name: "Expression of width" });
    await userEvent.clear(expr);
    await userEvent.type(expr, "bad(");
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(within(dialog).getByRole("alert").textContent).toContain("unexpected"));

    await userEvent.clear(expr);
    await userEvent.type(expr, "12");
    await userEvent.click(within(dialog).getByRole("button", { name: "New parameter" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of New parameter" }), "depth");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Expression of depth" }), "width*2");
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete width" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await closed();
    const writes = calls(engine, (id, p) => id === "parameters" && Object.keys(p).length > 0);
    // The refused call, then (the delete of `width` wins over its edit) the new parameter and the deletion.
    expect(writes.slice(1)).toEqual([
      { id: "parameters", params: { name: "depth", expr: "width*2", description: "" } },
      { id: "parameters", params: { delete: "width" } },
    ]);
  });

  it("keeps OK off while a name is bad or twice in the list", async () => {
    const { input } = await start({ parameters: () => ({ parameters: rows }) });
    await userEvent.type(input, "parameters{Enter}");
    const dialog = await findDialog("Parameters Manager");
    await userEvent.click(within(dialog).getByRole("button", { name: "New parameter" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name of New parameter" }), "1x");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Expression of 1x" }), "2");
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByText(/starts with a letter/)).toBeTruthy();
    const name = within(dialog).getByRole("textbox", { name: "Name of 1x" });
    await userEvent.clear(name);
    await userEvent.type(name, "width");
    expect(within(dialog).getByText("Another parameter has this name.")).toBeTruthy();
  });
});

describe("Constraint Settings", () => {
  const settings = {
    infer: false,
    distanceTolerance: 0.05,
    angleTolerance: 1,
    autoTypes: ["Coincident", "Parallel"],
    barsVisible: true,
    dimsVisible: true,
    barTransparency: 50,
  };

  it("sends only the settings that changed", async () => {
    const { engine, input } = await start({ constraintsettings: () => settings });
    await userEvent.type(input, "csettings{Enter}");
    const dialog = await findDialog("Constraint Settings");
    assertNoNativeControls(dialog);
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Infer constraints while drawing" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Tangent" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Coincident" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await closed();
    const writes = calls(engine, (id, p) => id === "constraintsettings" && Object.keys(p).length > 0);
    expect(writes).toEqual([
      { id: "constraintsettings", params: { infer: true, autoTypes: ["Parallel", "Tangent"] } },
    ]);
  });

  it("lists the constraints and removes one at once", async () => {
    const inspect = {
      constraints: [
        { id: 4, kind: "horizontal", refs: [{ handle: 255, sub: { kind: "whole" } }] },
        { id: 5, kind: "radius", refs: [{ handle: 16 }], name: "rad1", expr: "5" },
      ],
      dof: { message: "1 degree of freedom remains" },
      satisfied: true,
    };
    const { engine, input } = await start({
      constraintsettings: () => settings,
      "constraints.inspect": () => inspect,
      delconstraint: () => ({ removed: 1 }),
    });
    await userEvent.type(input, "constraintsettings{Enter}");
    const dialog = await findDialog("Constraint Settings");
    await userEvent.click(within(dialog).getByRole("tab", { name: "Constraints" }));
    const table = await within(dialog).findByRole("table", { name: "Constraints" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
    expect(table.textContent).toContain("rad1 = 5");
    expect(dialog.textContent).toContain("1 degree of freedom remains");
    await userEvent.click(within(table).getByRole("button", { name: "Delete the Radius constraint 5" }));
    await waitFor(() =>
      expect(calls(engine, (id) => id === "delconstraint")).toEqual([
        { id: "delconstraint", params: { ids: [5] } },
      ]),
    );
  });
});

describe("QuickCalc", () => {
  const units = {
    units: {
      length: [
        { id: "mm", symbol: "mm" },
        { id: "in", symbol: "in" },
      ],
      area: [],
      volume: [],
      angle: [],
    },
  };

  it("calculates with the engine, keeps a history, and sends the result to the command line", async () => {
    const { engine, input } = await start({
      cal: (p) => {
        const params = p as Record<string, JsonValue>;
        if (params.units === true) return units;
        if (params.expr === "1+") return { refuse: "unexpected end of expression" };
        if (params.convert !== undefined) return { value: 25.4, message: "1 in = 25.4 mm" };
        return { value: 14, message: "14" };
      },
    });
    await userEvent.type(input, "qc{Enter}");
    const dialog = await findDialog("QuickCalc");
    assertNoNativeControls(dialog);
    const expression = within(dialog).getByRole("textbox", { name: "Expression" });
    await userEvent.type(expression, "2+3*4{Enter}");
    // Enter calculates and leaves the dialog open.
    await waitFor(() => expect(within(dialog).getByLabelText("Result").textContent).toBe("14"));
    expect(screen.getByRole("dialog", { name: "QuickCalc" })).toBeTruthy();
    expect(engine.callsOf("cmd.execute").map((c) => c.params)).toContainEqual({
      id: "cal",
      params: { expr: "2+3*4", vars: {} },
    });
    expect(within(dialog).getByRole("list", { name: "History" }).textContent).toContain("2+3*4 = 14");

    // The keypad types into the expression, and `ans` carries the last result.
    await userEvent.click(within(dialog).getByRole("button", { name: "Last result" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Multiply" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "2" }));
    expect((expression as HTMLInputElement).value).toBe("2+3*4ans*2");
    await userEvent.click(within(dialog).getByRole("button", { name: "Calculate" }));
    await waitFor(() =>
      expect(engine.callsOf("cmd.execute").map((c) => c.params)).toContainEqual({
        id: "cal",
        params: { expr: "2+3*4ans*2", vars: { ans: 14 } },
      }),
    );

    // An error of the engine shows in place of the result.
    await userEvent.clear(expression);
    await userEvent.type(expression, "1+{Enter}");
    await waitFor(() =>
      expect(within(dialog).getByLabelText("Result").textContent).toContain("unexpected end"),
    );

    // The converter follows its fields.
    await userEvent.click(within(dialog).getByRole("tab", { name: "Units" }));
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Value" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Value" }), "1");
    await waitFor(() => expect(within(dialog).getByLabelText("Converted value").textContent).toBe("25.4"));

    // The result goes to the command line: the dialog closes and the text is typed there.
    await userEvent.click(within(dialog).getByRole("tab", { name: "Calculator" }));
    // The tab was left and comes back: its field is a new element holding the same text.
    const again = within(dialog).getByRole("textbox", { name: "Expression" });
    await userEvent.clear(again);
    await userEvent.type(again, "2+3*4{Enter}");
    await waitFor(() => expect(within(dialog).getByLabelText("Result").textContent).toBe("14"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Send to command line" }));
    await closed();
    await waitFor(() => expect((input as HTMLInputElement).value).toBe("14"));
  });

  it("reads a distance from two points picked on the drawing and puts it in the expression", async () => {
    const { engine, input } = await start({
      cal: (p) => {
        const params = p as Record<string, JsonValue>;
        if (params.units === true) return units;
        if (params.pick === "distance") return { value: 5, message: "5" };
        return { value: 0, message: "0" };
      },
    });
    serveCursor(engine, 0, 0);
    await userEvent.type(input, "quickcalc{Enter}");
    const dialog = await findDialog("QuickCalc");
    await userEvent.click(within(dialog).getByRole("tab", { name: "From the drawing" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Distance between two points" }));
    const bar = await screen.findByRole("region", { name: "Pick in the drawing" });
    expect(bar.textContent).toContain("Pick the first point.");
    clickCanvas();
    await waitFor(() =>
      expect(screen.getByRole("region", { name: "Pick in the drawing" }).textContent).toContain(
        "second point",
      ),
    );
    serveCursor(engine, 3, 4);
    clickCanvas(140, 120);
    const back = await findDialog("QuickCalc");
    await waitFor(() =>
      expect((within(back).getByRole("textbox", { name: "Expression" }) as HTMLInputElement).value).toBe("5"),
    );
    expect(engine.callsOf("cmd.execute").map((c) => c.params)).toContainEqual({
      id: "cal",
      params: {
        pick: "distance",
        points: [
          [0, 0],
          [3, 4],
        ],
      },
    });
  });
});

describe("External References", () => {
  it("lists the references and runs each action as a -xref command", async () => {
    let attached = true;
    const { engine, input } = await start({
      xref: () => ({
        xrefs: attached
          ? [
              {
                name: "site",
                path: "site.dxf",
                foundAt: "/v/site.dxf",
                type: "Attach",
                status: "Loaded",
                references: 1,
                objects: 3,
              },
            ]
          : [],
      }),
      "-xref": (p) => {
        if ((p as Record<string, JsonValue>).option === "detach") attached = false;
        return {};
      },
    });
    await userEvent.type(input, "xr{Enter}");
    const dialog = await findDialog("External References");
    assertNoNativeControls(dialog);
    const list = await within(dialog).findByRole("radiogroup", { name: "Attached references" });
    expect(list.textContent).toContain("Loaded");
    expect(list.textContent).toContain("site.dxf");
    expect(dialog.textContent).toContain("Found at /v/site.dxf");
    await userEvent.click(within(dialog).getByRole("button", { name: "Reload" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Make it an overlay" }));
    const path = within(dialog).getByRole("textbox", { name: "Path" });
    await userEvent.clear(path);
    await userEvent.type(path, "other/site.dxf{Enter}");
    await userEvent.click(within(dialog).getByRole("button", { name: "Detach" }));
    await waitFor(() => expect(within(dialog).getByText(/No references are attached/)).toBeTruthy());
    expect(calls(engine, (id) => id === "-xref").map((c) => c.params)).toEqual([
      { option: "reload", names: ["site"] },
      { option: "type", names: ["site"], overlay: true },
      { option: "path", names: ["site"], path: "other/site.dxf" },
      { option: "detach", names: ["site"] },
    ]);
  });

  it("XATTACH opens on the Attach tab, and Attach sends the placement", async () => {
    const { engine, input } = await start({ xref: () => ({ xrefs: [] }), xattach: () => ({ name: "plan" }) });
    await userEvent.type(input, "xa{Enter}");
    const dialog = await findDialog("External References");
    expect(within(dialog).getByRole("tab", { name: "Attach" }).getAttribute("aria-selected")).toBe("true");
    // Without a file nothing can be attached; a path that the drawing keeps does.
    expect(within(dialog).getByRole("button", { name: "Attach reference" })).toHaveProperty("disabled", true);
    await userEvent.click(within(dialog).getByRole("radio", { name: "A path the drawing keeps" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Path" }), "refs/plan.dxf");
    expect((within(dialog).getByRole("textbox", { name: "Name" }) as HTMLInputElement).value).toBe("plan");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Overlay" }));
    const x = within(dialog).getByRole("textbox", { name: "X" });
    await userEvent.clear(x);
    await userEvent.type(x, "5");
    await userEvent.click(within(dialog).getByRole("button", { name: "Attach reference" }));
    await waitFor(() => expect(calls(engine, (id) => id === "xattach")).toHaveLength(1));
    expect(calls(engine, (id) => id === "xattach")[0]?.params).toEqual({
      path: "refs/plan.dxf",
      name: "plan",
      overlay: true,
      at: [5, 0],
      scale: 1,
      rotation: 0,
    });
  });
});

describe("View Manager", () => {
  it("saves, renames, restores and deletes named views", async () => {
    const views = [
      { name: "North", space: "Model", center: [5, 6], height: 10, width: 20, layerSnapshot: false },
    ];
    const { engine, input } = await start({
      view: (p) => {
        const params = p as Record<string, JsonValue>;
        if (params.option === "settings") return { layerSnapshot: false };
        if (params.option === "save") {
          views.push({
            name: String(params.name),
            space: "Model",
            center: [0, 0],
            height: 1,
            width: 1,
            layerSnapshot: false,
          });
        }
        if (params.option === "delete") views.splice(0, 1);
        return { views };
      },
      rename: () => ({}),
    });
    await userEvent.type(input, "v{Enter}");
    const dialog = await findDialog("View Manager");
    assertNoNativeControls(dialog);
    const list = await within(dialog).findByRole("radiogroup", { name: "Named views" });
    expect(list.textContent).toContain("North");
    expect(within(dialog).getByLabelText("Properties of North").textContent).toContain("Model space");

    // A bad name keeps Save off.
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    await userEvent.type(name, "a/b");
    expect(within(dialog).getByRole("button", { name: "Save the current view" })).toHaveProperty(
      "disabled",
      true,
    );
    await userEvent.clear(name);
    await userEvent.type(name, "South{Enter}");
    await waitFor(() => expect(list.textContent).toContain("South"));

    const rename = within(dialog).getByRole("textbox", { name: "New name" });
    await userEvent.clear(rename);
    await userEvent.type(rename, "South 2");
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "North" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
    await closed();
    const writes = calls(
      engine,
      (id, p) => (id === "view" && p.option !== "list" && p.option !== "settings") || id === "rename",
    );
    expect(writes.map((c) => c.params)).toEqual([
      { option: "save", name: "South", layerSnapshot: false },
      { table: "view", from: "South", to: "South 2" },
      { option: "delete", names: ["North"] },
      { option: "restore", name: "South" },
    ]);
  });

  it("saves a window picked on the drawing", async () => {
    const { engine, input } = await start({
      view: (p) =>
        (p as Record<string, JsonValue>).option === "settings" ? { layerSnapshot: false } : { views: [] },
    });
    serveCursor(engine, 1, 2);
    await userEvent.type(input, "view{Enter}");
    const dialog = await findDialog("View Manager");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "Corner");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save a window…" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    clickCanvas();
    await waitFor(() =>
      expect(screen.getByRole("region", { name: "Pick in the drawing" }).textContent).toContain(
        "opposite corner",
      ),
    );
    serveCursor(engine, 7, 8);
    clickCanvas(150, 150);
    await findDialog("View Manager");
    await waitFor(() =>
      expect(calls(engine, (id, p) => id === "view" && p.option === "window")[0]?.params).toEqual({
        option: "window",
        name: "Corner",
        p1: [1, 2],
        p2: [7, 8],
        layerSnapshot: false,
      }),
    );
  });
});

describe("Viewports", () => {
  it("arranges the tiles, then saves, restores and deletes a named configuration", async () => {
    const configs: { name: string; viewports: number }[] = [{ name: "Quad", viewports: 4 }];
    const { engine } = await start({
      "-vports": (p) => {
        const params = p as Record<string, JsonValue>;
        if (params.option === "save") configs.push({ name: String(params.name), viewports: 2 });
        if (params.option === "delete") configs.splice(0, 1);
        return { tiles: [{ index: 1 }, { index: 2 }], configurations: configs };
      },
    });
    const dialog = await openFromMenu(["View", "Viewports", "New Viewports..."], "Viewports");
    assertNoNativeControls(dialog);
    expect(dialog.textContent).toContain("The Model tab shows 2 viewports.");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Three, large on the left" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "The whole display" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Create viewports" }));
    await closed();

    const again = await openFromMenu(["View", "Viewports", "New Viewports..."], "Viewports");
    await userEvent.click(within(again).getByRole("tab", { name: "Named viewports" }));
    expect(within(again).getByRole("radiogroup", { name: "Named configurations" }).textContent).toContain(
      "Quad",
    );
    await userEvent.type(within(again).getByRole("textbox", { name: "Name" }), "Pair{Enter}");
    await waitFor(() =>
      expect(within(again).getByRole("radiogroup", { name: "Named configurations" }).textContent).toContain(
        "Pair",
      ),
    );
    await userEvent.click(within(again).getByRole("radio", { name: "Quad" }));
    await userEvent.click(within(again).getByRole("button", { name: "Delete" }));
    await userEvent.click(within(again).getByRole("button", { name: "Restore" }));
    await closed();
    const writes = calls(engine, (id, p) => id === "-vports" && p.option !== "list");
    expect(writes.map((c) => c.params)).toEqual([
      { option: "3", arrangement: "left", applyTo: "display" },
      { option: "save", name: "Pair" },
      { option: "delete", names: ["Quad"] },
      { option: "restore", name: "Pair" },
    ]);
  });
});
