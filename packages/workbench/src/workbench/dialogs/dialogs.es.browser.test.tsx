// The dialogs and the shortcut menus in Spanish: every visible string comes from the catalog, and what the
// dialogs send to the engine does not change with the language.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { DIALOG_REGISTRY, serveCommands, writes } from "../../../test/dialogs.ts";
import { command, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());

/**
 * A Spanish interface sets up the untouched first drawing for its region when the engine is ready (the
 * browser locale is pinned to en-US in the test setup, so the interface language gives the locale).
 */
const STARTUP = { id: "new", params: { startup: true, locale: "es" } };

async function start() {
  const engine = workbenchEngine({ commands: [...DIALOG_REGISTRY, command("erase", "Erase")] });
  serveCommands(engine, { units: () => ({}), setvar: () => ({}) });
  render(
    <div style={{ height: "700px", display: "flex" }}>
      <BidCadWorkbench locale="es" theme="dark" engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
  await waitFor(() => expect(engine.callsOf("registry.commands").length).toBeGreaterThan(0));
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Formato" })).toBeTruthy());
  return { engine };
}

describe("in Spanish", () => {
  it("shows the Units dialog in Spanish and sends the same units command", async () => {
    const { engine } = await start();
    await userEvent.click(screen.getByRole("menuitem", { name: "Formato" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /Unidades/ }));
    await screen.findByRole("dialog", { name: "Unidades de dibujo" }, { timeout: 15_000 });
    await waitFor(() => expect(screen.queryByText("Cargando…")).toBeNull());
    const dialog = screen.getByRole("dialog", { name: "Unidades de dibujo" });
    const length = within(dialog).getByRole("group", { name: "Longitud" });
    const [type, precision] = within(length).getAllByRole("combobox");
    expect(type?.textContent).toBe("Decimal");
    await userEvent.click(precision as HTMLElement);
    await userEvent.click(await screen.findByRole("option", { name: "0,00" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceptar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(writes(engine)).toEqual([
      STARTUP,
      { id: "units", params: { lunits: 2, luprec: 2, aunits: 0, auprec: 0, insunits: 4 } },
    ]);
  });

  it("shows the shortcut menu in Spanish", async () => {
    const { engine } = await start();
    act(() => {
      engine.pushDelta({ selection: ["1A"] });
    });
    fireEvent.contextMenu(screen.getByRole("application"), { clientX: 30, clientY: 30 });
    const menu = await screen.findByRole("menu");
    const labels = within(menu)
      .getAllByRole("menuitem")
      .map((i) => i.querySelector("span.truncate")?.textContent);
    expect(labels).toContain("Borrar");
    expect(labels).toContain("Deseleccionar todo");
    expect(labels).not.toContain("Erase");
  });
});
