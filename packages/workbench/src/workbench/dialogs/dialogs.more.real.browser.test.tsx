// The other batch A dialogs against the real engine worker (needs `cargo xtask wasm --dev`): each opens on what
// the engine holds, and what OK sends is what the engine then reports.
import { createEngine, type EngineApi, memoryJournal } from "@bidcad/engine-client";
import { configure, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { findDialog, findMenuItem, pickerLoaded, resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

// Every wait here is a round trip through the real engine in a worker; on a loaded shared machine that can take
// several seconds, so waits get the same 15 s allowance as the dialog loading wait instead of the 1 s default.
configure({ asyncUtilTimeout: 15_000 });

beforeEach(() => resetStorage());

async function start(): Promise<EngineApi> {
  const engine = createEngine({ journal: memoryJournal() });
  render(
    <div style={{ height: "800px", display: "flex" }}>
      <BidCadWorkbench locale="en" theme="dark" engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"), {
    timeout: 30_000,
  });
  await waitFor(() => expect(screen.getByRole("tab", { name: /Drawing/ })).toBeTruthy());
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Format" })).toBeTruthy());
  return engine;
}

async function openDialog(menu: string, item: RegExp, title: string): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: menu }));
  await userEvent.click(await findMenuItem(item));
  await findDialog(title);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull(), { timeout: 15_000 });
  return screen.getByRole("dialog", { name: title });
}

async function getvar(engine: EngineApi, name: string): Promise<unknown> {
  const reply = await engine.call("cmd.execute", { id: "getvar", params: { name } });
  return (reply.value as { value: unknown }).value;
}

const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

describe("Format > Layers against the real engine", () => {
  it("creates a layer, sets its color to red and the Layers palette shows a red swatch", async () => {
    await start();
    const dialog = await openDialog("Format", /Layers/, "Layer Properties Manager");
    await userEvent.click(within(dialog).getByRole("button", { name: "New layer" }));
    await userEvent.keyboard("{Enter}");
    await userEvent.click(within(dialog).getByRole("button", { name: /^Color of Layer1: / }));
    const picker = await pickerLoaded(await screen.findByRole("dialog", { name: "Color of Layer1" }));
    await userEvent.click(within(picker).getByRole("gridcell", { name: "Index 1, Red" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await closed();
    const palette = await screen.findByRole("grid", { name: "Layers" });
    await waitFor(() => expect(palette.querySelector('[data-layer="Layer1"]')).not.toBeNull());
    const swatch = within(palette.querySelector('[data-layer="Layer1"]') as HTMLElement).getByRole("button", {
      name: "Color of Layer1: Index 1, Red",
    });
    expect(swatch).toBeTruthy();
  });
});

describe("the other dialogs against the real engine", () => {
  it.each([
    ["Format", /Text Style/, "Text Style", "OK"],
    ["Format", /Point Style/, "Point Style", "OK"],
    ["Format", /^Linetype(\.\.\.|…)$/, "Linetype Manager", "OK"],
    ["Format", /Color/, "Select Color", "OK"],
    ["Format", /Lineweight/, "Lineweight", "OK"],
    ["Tools", /Options/, "Options", "OK"],
    ["Dimension", /Dimension Style/, "Dimension Style Manager", "Close"],
  ] as const)("%s > %s opens on what the engine holds and closes", async (menu, item, title, button) => {
    await start();
    const dialog = await openDialog(menu, item, title);
    expect(within(dialog).queryByRole("alert")).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: button }));
    await closed();
  });

  it("Text Style makes a style and Point Style changes PDMODE in the engine", async () => {
    const engine = await start();
    let dialog = await openDialog("Format", /Text Style/, "Text Style");
    await userEvent.click(within(dialog).getByRole("button", { name: "New" }));
    const name = within(dialog).getByRole("textbox", { name: "Style name" });
    await userEvent.clear(name);
    await userEvent.type(name, "Notes");
    const height = within(dialog).getByRole("textbox", { name: "Text height (0 asks each time)" });
    await userEvent.clear(height);
    await userEvent.type(height, "2.5");
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await closed();
    const styles = (await engine.call("cmd.execute", { id: "style.list", params: {} })).value as {
      styles: Array<{ name: string; height: number }>;
    };
    expect(styles.styles.find((s) => s.name === "Notes")?.height).toBe(2.5);

    dialog = await openDialog("Format", /Point Style/, "Point Style");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Circle with a plus" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    await closed();
    expect(await getvar(engine, "PDMODE")).toBe(34);
  });

  it("Dimension Style Manager makes a new style and sets it current", async () => {
    const engine = await start();
    const manager = await openDialog("Dimension", /Dimension Style/, "Dimension Style Manager");
    await userEvent.click(within(manager).getByRole("button", { name: "New…" }));
    await findDialog("New Dimension Style");
    await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
    const editor = screen.getByRole("dialog", { name: "New Dimension Style" });
    await userEvent.type(within(editor).getByRole("textbox", { name: "New style name" }), "Notes");
    await userEvent.click(within(editor).getByRole("tab", { name: "Text" }));
    const height = within(editor).getByRole("textbox", { name: "Text height" });
    await userEvent.clear(height);
    await userEvent.type(height, "0.35");
    await userEvent.click(within(editor).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "New Dimension Style" })).toBeNull());
    await userEvent.click(await within(manager).findByRole("button", { name: "Notes" }));
    await userEvent.click(within(manager).getByRole("button", { name: "Set current" }));
    await waitFor(() =>
      expect(within(manager).getByRole("button", { name: /Notes/ }).textContent).toContain("Current"),
    );
    const answer = (await engine.call("cmd.execute", { id: "dimstyle.list", params: { name: "Notes" } }))
      .value as { current: string; style: { textHeight: number } };
    expect(answer.current).toBe("Notes");
    expect(answer.style.textHeight).toBe(0.35);
  });
});
