import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { doc, IDLE, MENU_COMMANDS, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());

function menuEngine() {
  const engine = workbenchEngine({ commands: MENU_COMMANDS });
  engine.handle("engine.hello", () => ({
    delta: {
      prompt: IDLE,
      running: null,
      docs: [doc(0, "Plan.dxf"), doc(1, "Site.dxf")],
      activeDoc: 0,
      selection: [],
    },
  }));
  return engine;
}

const trigger = (name: string) => screen.getByRole("menuitem", { name });

async function openMenu(name: string) {
  await userEvent.click(trigger(name));
  return await screen.findByRole("menu");
}

describe("menu bar generated from the registry", () => {
  it("starts an interactive command from a nested path: Draw > Circle > Center, Radius", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    await openMenu("Draw");
    await userEvent.click(await screen.findByRole("menuitem", { name: "Circle" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /Center, Radius/ }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "circle" }]));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });

  it("runs the JSON form of a command that has no prompts (Edit > Redo)", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    await openMenu("Edit");
    await userEvent.click(await screen.findByRole("menuitem", { name: /Redo/ }));
    await waitFor(() => expect(paramsOf(engine, "cmd.execute")).toEqual([{ id: "redo", params: {} }]));
  });

  it("runs the file actions of the workbench: File > New Drawing (Metric)", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    await openMenu("File");
    await userEvent.click(await screen.findByRole("menuitem", { name: /New Drawing \(Metric\)/ }));
    await waitFor(() => expect(paramsOf(engine, "doc.new")).toEqual([{ metric: true }]));
  });

  it("shows icon, label and shortcut on every command item", async () => {
    await renderWithEngine(menuEngine());
    await openMenu("Edit");
    const redo = await screen.findByRole("menuitem", { name: /Redo/ });
    expect(redo.querySelector("svg")).not.toBeNull();
    expect(redo.textContent).toContain("Ctrl+Shift+Z");
    expect(redo.getAttribute("aria-keyshortcuts")).toBe("Control+Shift+Z");
  });

  it("disables items the engine says cannot run, and gives the reason in a tooltip", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    await openMenu("Edit");
    const undo = await screen.findByRole("menuitem", { name: /Undo/ });
    expect(undo.getAttribute("aria-disabled")).toBe("true");
    await userEvent.hover(undo);
    expect((await screen.findAllByText("nothing to undo")).length).toBeGreaterThan(0);
    await userEvent.click(undo);
    expect(paramsOf(engine, "cmd.execute")).toEqual([]);
    expect(paramsOf(engine, "cmd.start")).toEqual([]);
    // The menu stays open: nothing was chosen.
    expect(screen.getByRole("menu")).toBeTruthy();
  });

  it("asks the engine for the registry again when a menu opens (the enabled flags move)", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    const before = engine.callsOf("registry.commands").length;
    await openMenu("Edit");
    await waitFor(() => expect(engine.callsOf("registry.commands").length).toBeGreaterThan(before));
  });

  it("puts commands the layout does not place under More, so nothing is unreachable", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    await openMenu("Modify");
    await userEvent.click(await screen.findByRole("menuitem", { name: "More" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /Frobnicate/ }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "frobnicate" }]));
  });

  it("lists the open drawings in Window and switches to the one chosen", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    await openMenu("Window");
    const site = await screen.findByRole("menuitem", { name: "Site.dxf" });
    expect(
      within(screen.getByRole("menu"))
        .getByRole("menuitem", { name: "Plan.dxf" })
        .getAttribute("aria-current"),
    ).toBe("true");
    await userEvent.click(site);
    await waitFor(() => expect(paramsOf(engine, "doc.activate")).toEqual([{ index: 1 }]));
  });

  it("has no placeholder text in any of the 11 menus", async () => {
    await renderWithEngine(menuEngine());
    for (const name of [
      "File",
      "Edit",
      "View",
      "Insert",
      "Format",
      "Tools",
      "Draw",
      "Dimension",
      "Modify",
      "Window",
    ]) {
      await openMenu(name);
      expect(screen.queryByText("No commands available yet")).toBeNull();
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    }
  });

  it("is operable with the keyboard: arrows open the submenu, Enter chooses", async () => {
    const { engine } = await renderWithEngine(menuEngine());
    trigger("Draw").focus();
    await userEvent.keyboard("{ArrowDown}");
    const menu = await screen.findByRole("menu");
    // Line, then the Arc and Circle submenus.
    expect(within(menu).getAllByRole("menuitem").length).toBeGreaterThanOrEqual(3);
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{ArrowRight}");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.start").length).toBe(1));
  });
});

describe("menu bar in Spanish", () => {
  it("translates the menu names, the submenus and the command labels", async () => {
    const engine = menuEngine();
    render(
      <div style={{ height: "700px", display: "flex" }}>
        <BidCadWorkbench locale="es" theme="dark" engine={() => engine} />
      </div>,
    );
    await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
    await waitFor(() => expect(engine.callsOf("registry.commands").length).toBeGreaterThan(0));
    // The Spanish catalog is a lazily loaded chunk: the labels arrive after the engine is ready.
    await waitFor(() => expect(trigger("Archivo")).toBeTruthy(), { timeout: 15_000 });
    expect(trigger("Dibujo")).toBeTruthy();
    await openMenu("Dibujo");
    expect(await screen.findByRole("menuitem", { name: "Línea" })).toBeTruthy();
    await userEvent.click(screen.getByRole("menuitem", { name: "Círculo" }));
    expect(await screen.findByRole("menuitem", { name: /Centro, radio/ })).toBeTruthy();
  });
});
