import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { resetUi } from "../../test/helpers.ts";
import { I18nProvider } from "../i18n/index.ts";
import { startThemeSync } from "../state/theme.ts";
import { LAYOUT_LIMITS, useUi } from "../state/ui.ts";
import { Workbench } from "./Workbench.tsx";

beforeEach(() => resetUi());

function renderWorkbench() {
  return render(
    <I18nProvider>
      <Workbench />
    </I18nProvider>,
  );
}

const MENUS = [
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
  "Help",
];

describe("Workbench static shell", () => {
  it("has the 11 top-level menus in order", () => {
    renderWorkbench();
    const menubar = screen.getByRole("menubar", { name: "Main menu" });
    expect(
      within(menubar)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(MENUS);
  });

  it("opens an empty menu with a disabled placeholder item and closes it with Escape", async () => {
    renderWorkbench();
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    const item = await screen.findByRole("menuitem", { name: "No commands available yet" });
    expect(item.getAttribute("aria-disabled")).toBe("true");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });

  it("has the wordmark, quick access toolbar, tool sets, file tabs, canvas and status bar", () => {
    renderWorkbench();
    expect(screen.getByText("Cad").parentElement?.textContent).toBe("BidCad");
    const quick = screen.getByRole("toolbar", { name: "Quick access toolbar" });
    expect(
      within(quick)
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label")),
    ).toEqual(["New", "Open", "Save", "Undo", "Redo"]);
    expect(screen.getByRole("complementary", { name: "Tool sets" })).toBeTruthy();
    expect(within(screen.getByRole("tablist", { name: "Tool set" })).getAllByRole("tab")).toHaveLength(8);
    expect(screen.getByRole("tab", { name: "Untitled" })).toBeTruthy();
    expect(screen.getByRole("contentinfo")).toBeTruthy();
    expect(screen.getByText("Engine not loaded", { exact: true }).tagName).toBe("OUTPUT");
  });

  it("hosts a canvas named bc-canvas that fills its region", () => {
    renderWorkbench();
    const canvas = document.getElementById("bc-canvas");
    expect(canvas).toBeInstanceOf(HTMLCanvasElement);
    expect(canvas?.getAttribute("aria-label")).toBe("Drawing canvas");
    expect(canvas?.tabIndex).toBe(0);
  });

  it("shows a visual-only command line", () => {
    renderWorkbench();
    expect(screen.getByRole("log", { name: "Command history" })).toBeTruthy();
    const input = screen.getByRole("textbox", { name: "Command line" });
    expect(input).toHaveProperty("readOnly", true);
  });

  it("has the eight mode toggles with their pressed state", async () => {
    renderWorkbench();
    const group = screen.getByRole("group", { name: "Drafting modes" });
    const toggles = within(group).getAllByRole("button");
    expect(toggles.map((toggle) => toggle.textContent)).toEqual([
      "SNAP",
      "GRID",
      "ORTHO",
      "POLAR",
      "OSNAP",
      "OTRACK",
      "DYN",
      "LWT",
    ]);
    const snap = within(group).getByRole("button", { name: "SNAP" });
    expect(snap.getAttribute("aria-pressed")).toBe("false");
    await userEvent.click(snap);
    expect(snap.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("status", { name: "Cursor coordinates" }).textContent).toBe(
      "0.0000, 0.0000, 0.0000",
    );
  });

  it("has Layers and Properties panels with a zero selection count", () => {
    renderWorkbench();
    expect(screen.getByRole("region", { name: "Layers" })).toBeTruthy();
    const properties = screen.getByRole("region", { name: "Properties" });
    expect(properties.textContent).toContain("0 objects selected");
  });

  it("keeps tool buttons disabled until an engine exists", () => {
    renderWorkbench();
    expect(screen.getByRole("button", { name: "Line" })).toHaveProperty("disabled", true);
    expect(screen.getByRole("button", { name: "Undo" })).toHaveProperty("disabled", true);
  });
});

describe("Workbench layout", () => {
  it("resizes and persists the tool sets and dock widths with the keyboard", async () => {
    renderWorkbench();
    const tools = screen.getByRole("separator", { name: "Resize tool sets" });
    const dock = screen.getByRole("separator", { name: "Resize palettes" });
    const layers = screen.getByRole("separator", { name: "Resize layers panel" });
    expect(tools.getAttribute("aria-valuenow")).toBe(String(LAYOUT_LIMITS.toolSetsWidth.initial));

    tools.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(useUi.getState().toolSetsWidth).toBe(LAYOUT_LIMITS.toolSetsWidth.initial + 8);

    dock.focus();
    await userEvent.keyboard("{ArrowLeft}"); // the dock grows towards the left
    expect(useUi.getState().dockWidth).toBe(LAYOUT_LIMITS.dockWidth.initial + 8);

    layers.focus();
    await userEvent.keyboard("{End}");
    expect(useUi.getState().layersHeight).toBe(LAYOUT_LIMITS.layersHeight.max);

    const stored = JSON.parse(localStorage.getItem("bidcad.ui") ?? "null");
    expect(stored.state.toolSetsWidth).toBe(LAYOUT_LIMITS.toolSetsWidth.initial + 8);
  });

  it("applies the stored layout on first render", () => {
    useUi.setState({ toolSetsWidth: 300 });
    renderWorkbench();
    expect(screen.getByRole("separator", { name: "Resize tool sets" }).getAttribute("aria-valuenow")).toBe(
      "300",
    );
  });
});

describe("Workbench appearance", () => {
  it("toggles the theme, updates <html data-theme> and stores the choice", async () => {
    const stop = startThemeSync();
    renderWorkbench();
    await userEvent.click(screen.getByRole("button", { name: /switch to (light|dark) theme/i }));
    const first = document.documentElement.dataset.theme;
    expect(first === "light" || first === "dark").toBe(true);
    const label = first === "light" ? "Switch to dark theme" : "Switch to light theme";
    await userEvent.click(screen.getByRole("button", { name: label }));
    expect(document.documentElement.dataset.theme).not.toBe(first);
    expect(useUi.getState().theme).toBe(document.documentElement.dataset.theme);
    stop();
  });

  it("switches to Spanish, loads the catalog lazily and sets <html lang>", async () => {
    useUi.setState({ language: "en" });
    renderWorkbench();
    await userEvent.click(screen.getByRole("button", { name: "Change language" }));
    expect(await screen.findByRole("menuitem", { name: "Archivo" })).toBeTruthy();
    expect(document.documentElement.lang).toBe("es");
    expect(screen.getByRole("status", { name: "Coordenadas del cursor" })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Línea de comandos" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Propiedades" }).textContent).toContain(
      "0 objetos seleccionados",
    );
    expect(document.body.textContent).not.toMatch(/\{[a-z]+\}/);
  });

  it("falls back to English text while a catalog is not loaded", () => {
    useUi.setState({ language: "es" });
    renderWorkbench();
    expect(screen.getByRole("menuitem", { name: /^(File|Archivo)$/ })).toBeTruthy();
  });
});
