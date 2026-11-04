// The batch B dialogs in Spanish: every visible string comes from the catalog, and what they send to the
// engine does not change with the language.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { BATCH_B_REGISTRY, batchWrites, resetShortcuts } from "../../../test/batchb.ts";
import { serveCommands } from "../../../test/dialogs.ts";
import { workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

/**
 * A Spanish interface sets up the untouched first drawing for its region when the engine is ready (the
 * browser locale is pinned to en-US in the test setup, so the interface language gives the locale).
 */
const STARTUP = { id: "new", params: { startup: true, locale: "es" } };

beforeEach(() => {
  resetStorage();
  resetShortcuts();
});

async function start(handlers: Parameters<typeof serveCommands>[1]) {
  const engine = workbenchEngine({ commands: BATCH_B_REGISTRY });
  serveCommands(engine, handlers);
  render(
    <div style={{ height: "700px", display: "flex" }}>
      <BidCadWorkbench locale="es" theme="dark" engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
  await waitFor(() => expect(engine.callsOf("registry.commands").length).toBeGreaterThan(0));
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Edición" })).toBeTruthy());
  return { engine };
}

async function openDialog(menu: string, item: string, title: string): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: menu }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
  await screen.findByRole("dialog", { name: title }, { timeout: 15_000 });
  await waitFor(() => expect(screen.queryByText("Cargando…")).toBeNull());
  return screen.getByRole("dialog", { name: title });
}

describe("batch B dialogs in Spanish", () => {
  it("Quick Select is in Spanish and sends the same qselect call", async () => {
    const { engine } = await start({
      "qselect.info": () => ({ count: 2, types: [{ type: "Circle", count: 2 }], properties: ["radius"] }),
      qselect: () => ({ selected: 2, handles: ["1", "2"] }),
    });
    const dialog = await openDialog("Edición", "Selección rápida...", "Selección rápida");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Tipo de objeto" }));
    await userEvent.click(await screen.findByRole("option", { name: "Círculo (2)" }));
    await userEvent.click(
      within(dialog).getByRole("radio", { name: "Excluir del nuevo conjunto de selección" }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceptar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(batchWrites(engine)).toEqual([
      STARTUP,
      { id: "qselect", params: { applyTo: "drawing", mode: "exclude", type: "Circle" } },
    ]);
  });

  it("Find and Replace is in Spanish and counts in Spanish", async () => {
    await start({ find: () => ({ matches: [{ handle: "2A", type: "Text", count: 2 }], total: 2 }) });
    const dialog = await openDialog("Edición", "Buscar...", "Buscar y reemplazar");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Buscar" }), "puerta");
    await userEvent.click(within(dialog).getByRole("button", { name: "Buscar" }));
    expect(await within(dialog).findByText("2 coincidencias en 1 objeto")).toBeTruthy();
  });

  it("Insert Block is in Spanish", async () => {
    await start({
      "blocks.list": () => ({ blocks: [{ name: "Puerta", entities: 1, description: "", dynamic: false }] }),
    });
    const dialog = await openDialog("Insertar", "Bloque...", "Insertar bloque");
    expect(within(dialog).getByRole("group", { name: "Punto de inserción" })).toBeTruthy();
    expect(within(dialog).getByRole("checkbox", { name: "Descomponer" })).toBeTruthy();
    expect(within(dialog).getByRole("option", { name: "Puerta" })).toBeTruthy();
  });

  it("Hatch and Gradient is in Spanish", async () => {
    await start({ "hatch.patterns": () => ({ standard: ["SOLID", "ANSI31"], user: [] }) });
    const dialog = await openDialog("Dibujo", "Sombreado...", "Sombreado y degradado");
    expect(within(dialog).getByRole("tab", { name: "Degradado" })).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Elegir puntos" })).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Seleccionar objetos" })).toBeTruthy();
  });

  it("the Blocks palette tab is in Spanish", async () => {
    await start({});
    expect(screen.getByRole("tab", { name: "Paleta de bloques" })).toBeTruthy();
  });
});
