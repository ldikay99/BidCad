// The menus, tool sets, layers palette and properties palette against the real engine worker (needs
// `cargo xtask wasm --dev`): the layout names only commands the engine has, every menu path is reachable,
// and the palettes' commands do what the palettes say.
import { createEngine, memoryJournal } from "@bidcad/engine-client";
import { configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { createI18n } from "@bidcad/i18n";
import { resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";
import { menuText } from "../menus/labels.ts";
import { type LayoutNode, MENU_LAYOUT, MENU_NAMES } from "../menus/layout.ts";
import { buildMenus, iconOf, menuLabel, reachableIds } from "../menus/model.ts";
import { QUICK_ACCESS, TOOL_SETS } from "../toolbars/toolsets.ts";

// Every wait here is a round trip through the real engine in a worker; on a loaded shared machine that can take
// several seconds, so waits get the same 15 s allowance as the dialog loading wait instead of the 1 s default.
configure({ asyncUtilTimeout: 15_000 });

beforeEach(() => resetStorage());

const host = () => screen.getByTestId("canvas-host");

async function start() {
  render(
    <div style={{ height: "800px", display: "flex" }}>
      <BidCadWorkbench locale="en" theme="dark" engine={() => createEngine({ journal: memoryJournal() })} />
    </div>,
  );
  await waitFor(() => expect(host().dataset.engine).toBe("ready"), { timeout: 30_000 });
  await waitFor(() => expect(screen.getByRole("tab", { name: /Drawing/ })).toBeTruthy());
  return screen.getByRole("textbox", { name: "Command line" });
}

function layoutIds(nodes: readonly LayoutNode[], out: string[] = []): string[] {
  for (const n of nodes) {
    if (typeof n === "string") {
      if (n !== "-") out.push(n);
    } else if ("items" in n) layoutIds(n.items, out);
  }
  return out;
}

function submenuNames(nodes: readonly LayoutNode[], out: string[] = []): string[] {
  for (const n of nodes) {
    if (typeof n === "object" && "sub" in n) {
      out.push(n.sub);
      if ("items" in n) submenuNames(n.items, out);
    }
  }
  return out;
}

describe("menus and tool sets against the real registry", () => {
  it("names only commands the engine has, and gives every one an icon where one is shown", async () => {
    const engine = createEngine({ journal: memoryJournal() });
    try {
      await engine.ready;
      const registry = (await engine.commands()).value;
      const known = new Set(registry.map((c) => c.id));
      const layout = Object.values(MENU_LAYOUT).flatMap((nodes) => layoutIds(nodes));
      const tools = TOOL_SETS.flatMap((s) => s.tools.map((t) => t.id));
      const quick = QUICK_ACCESS.flatMap((e) => (e !== "-" && "id" in e ? [e.id] : []));
      expect([...layout, ...tools, ...quick].filter((id) => !known.has(id))).toEqual([]);
      expect(TOOL_SETS.flatMap((s) => s.tools).filter((t) => (t.icon ?? iconOf(t.id)) === undefined)).toEqual(
        [],
      );
      expect(quick.filter((id) => iconOf(id) === undefined)).toEqual([]);
    } finally {
      engine.terminate();
    }
  });

  it("reaches every command the engine puts in a menu, and each menu has items", async () => {
    const engine = createEngine({ journal: memoryJournal() });
    try {
      await engine.ready;
      const registry = (await engine.commands()).value;
      const menus = buildMenus(registry, { ready: true, hasDoc: true, docs: [], activeDoc: null });
      expect(menus.map((m) => m.name)).toEqual([...MENU_NAMES]);
      const reachable = reachableIds(menus);
      expect(registry.filter((c) => c.menu.length > 0 && !reachable.has(c.id)).map((c) => c.id)).toEqual([]);
      for (const menu of menus.filter((m) => m.name !== "Window")) {
        expect(menu.entries.length, menu.name).toBeGreaterThan(0);
      }
    } finally {
      engine.terminate();
    }
  });

  it("has a catalog entry for every label of the curated layouts (Spanish too)", async () => {
    const engine = createEngine({ journal: memoryJournal() });
    try {
      await engine.ready;
      const registry = (await engine.commands()).value;
      const byId = new Map(registry.map((c) => [c.id, c] as const));
      const table = menuText(createI18n({ locale: "en" }).t);
      const wanted = new Set<string>(MENU_NAMES);
      for (const nodes of Object.values(MENU_LAYOUT))
        for (const name of submenuNames(nodes)) wanted.add(name);
      const ids = [
        ...Object.values(MENU_LAYOUT).flatMap((nodes) => layoutIds(nodes)),
        ...TOOL_SETS.flatMap((s) => s.tools.map((t) => t.id)),
      ];
      for (const id of ids) {
        const info = byId.get(id);
        if (info === undefined) continue;
        wanted.add(menuLabel(info));
        wanted.add(info.label);
      }
      expect([...wanted].filter((text) => !(text in table))).toEqual([]);
    } finally {
      engine.terminate();
    }
  });
});

describe("layers palette with the real engine", () => {
  it("creates a layer, makes it current and turns it off", async () => {
    const input = await start();
    const layersGrid = await screen.findByRole("grid", { name: "Layers" });
    await waitFor(() => expect(within(layersGrid).getAllByRole("row").length).toBeGreaterThan(1));

    await userEvent.click(screen.getByRole("button", { name: "New layer" }));
    const field = await screen.findByRole("textbox", { name: "Layer name" }, { timeout: 10_000 });
    expect((field as HTMLInputElement).value).toBe("Layer1");
    await userEvent.keyboard("Walls{Enter}");
    const row = () => document.querySelector<HTMLElement>('[role="row"][data-layer="Walls"]');
    await waitFor(() => expect(row()).not.toBeNull(), { timeout: 10_000 });

    await userEvent.dblClick(row() as HTMLElement);
    await waitFor(() => expect(row()?.hasAttribute("data-current")).toBe(true), { timeout: 10_000 });
    expect(document.querySelector('[role="row"][data-layer="0"]')?.hasAttribute("data-current")).toBe(false);

    await userEvent.click(within(row() as HTMLElement).getByRole("button", { name: "Turn off Walls" }));
    await waitFor(
      () => expect(within(row() as HTMLElement).getByRole("button", { name: "Turn on Walls" })).toBeTruthy(),
      {
        timeout: 10_000,
      },
    );

    // A command typed at the command line moves the marker too (the palette follows the engine).
    await userEvent.click(input);
    await userEvent.keyboard("-layer set 0 {Enter}");
    await waitFor(
      () =>
        expect(document.querySelector('[role="row"][data-layer="0"]')?.hasAttribute("data-current")).toBe(
          true,
        ),
      {
        timeout: 10_000,
      },
    );
  });

  it("refuses to delete the current layer and says so", async () => {
    await start();
    await screen.findByRole("grid", { name: "Layers" });
    const zero = await waitFor(() => {
      const r = document.querySelector<HTMLElement>('[role="row"][data-layer="0"]');
      if (r === null) throw new Error("no layer 0 yet");
      return r;
    });
    await userEvent.click(zero);
    await userEvent.click(screen.getByRole("button", { name: "Delete layer" }));
    expect(await screen.findByText(/cannot delete/i, undefined, { timeout: 10_000 })).toBeTruthy();
  });
});

describe("properties palette with the real engine", () => {
  async function circleSelected() {
    const input = await start();
    await userEvent.click(input);
    await userEvent.keyboard("circle 0,0 5 ");
    await waitFor(() => expect(Number(host().dataset.entities)).toBe(1), { timeout: 15_000 });
    await userEvent.keyboard("select l  ");
    const properties = within(screen.getByRole("region", { name: "Properties" }));
    await properties.findByText("1 object selected", undefined, { timeout: 15_000 });
    return { input, properties };
  }

  it("shows the selected circle's layer and geometry, and edits them through the engine", async () => {
    const { properties } = await circleSelected();
    await waitFor(() => expect(properties.getByRole("combobox", { name: "Layer" }).textContent).toBe("0"), {
      timeout: 10_000,
    });
    await waitFor(() => expect((properties.getByLabelText("Radius") as HTMLInputElement).value).toBe("5"));
    expect((properties.getByLabelText("Diameter") as HTMLInputElement).value).toBe("10");

    const radius = properties.getByLabelText("Radius") as HTMLInputElement;
    await userEvent.clear(radius);
    await userEvent.type(radius, "8{Enter}");
    await waitFor(
      () => expect((properties.getByLabelText("Diameter") as HTMLInputElement).value).toBe("16"),
      {
        timeout: 10_000,
      },
    );

    // The layer list holds the drawing's layers; a new one can be chosen.
    await userEvent.click(screen.getByRole("button", { name: "New layer" }));
    await screen.findByRole("textbox", { name: "Layer name" }, { timeout: 10_000 });
    await userEvent.keyboard("Walls{Enter}");
    // The list is the kit's own, portaled out of the panel: open it and look for the new layer.
    await waitFor(
      async () => {
        await userEvent.click(properties.getByRole("combobox", { name: "Layer" }));
        expect(await screen.findByRole("option", { name: "Walls" })).toBeTruthy();
      },
      { timeout: 10_000 },
    );
    await userEvent.click(screen.getByRole("option", { name: "Walls" }));
    await waitFor(
      () => expect(properties.getByRole("combobox", { name: "Layer" }).textContent).toBe("Walls"),
      {
        timeout: 10_000,
      },
    );
  });

  it("changes colour and transparency of the selection", async () => {
    const { properties } = await circleSelected();
    await userEvent.click(await properties.findByRole("button", { name: /^Color: / }));
    await userEvent.click(await screen.findByRole("gridcell", { name: "Index 1, Red" }));
    await waitFor(
      () =>
        expect(properties.getByRole("button", { name: /^Color: / }).getAttribute("aria-label")).toBe(
          "Color: Index 1, Red",
        ),
      { timeout: 10_000 },
    );
    await userEvent.click(properties.getByRole("combobox", { name: "Transparency" }));
    await userEvent.click(await screen.findByRole("option", { name: "40%" }));
    await waitFor(
      () => expect(properties.getByRole("combobox", { name: "Transparency" }).textContent).toBe("40%"),
      { timeout: 10_000 },
    );
  });

  it("shows the drawing's current layer and units (a new drawing is imperial) when nothing is selected", async () => {
    await start();
    const properties = within(screen.getByRole("region", { name: "Properties" }));
    expect(await properties.findByText("Current layer", undefined, { timeout: 15_000 })).toBeTruthy();
    expect(await properties.findByText("Inches", undefined, { timeout: 10_000 })).toBeTruthy();
  });
});
