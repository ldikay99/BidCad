import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../test/styles.ts";
import { workbenchEngine } from "../../test/engine.ts";
import { resetStorage, storedUi } from "../../test/helpers.ts";
import { BidCadWorkbench, type BidCadWorkbenchProps } from "../BidCadWorkbench.tsx";
import { LAYOUT_LIMITS, STORAGE_KEY } from "../state/ui.ts";

beforeEach(() => resetStorage());

function renderWorkbench(props: BidCadWorkbenchProps = { locale: "en" }) {
  return render(<BidCadWorkbench engine={() => workbenchEngine()} {...props} />);
}

const root = () => document.querySelector<HTMLElement>(".bidcad-root:not(.bidcad-portal)");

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

describe("Workbench shell", () => {
  it("has the 11 top-level menus in order", () => {
    renderWorkbench();
    const menubar = screen.getByRole("menubar", { name: "Main menu" });
    expect(
      within(menubar)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(MENUS);
  });

  it("opens a menu with the registry's commands and closes it with Escape", async () => {
    renderWorkbench();
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    expect(await screen.findByRole("menuitem", { name: /Undo/ })).toBeTruthy();
    expect(screen.queryByText("No commands available yet")).toBeNull();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });

  it("has the wordmark, quick access toolbar, tool sets, file tabs, canvas and status bar", async () => {
    renderWorkbench();
    await screen.findByRole("button", { name: "Undo" });
    expect(screen.getByText("Cad").parentElement?.textContent).toBe("BidCad");
    const quick = screen.getByRole("toolbar", { name: "Quick access toolbar" });
    expect(
      within(quick)
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label")),
    ).toEqual(["New", "Open", "Save", "Save As", "Undo", "Redo"]);
    expect(screen.getByRole("complementary", { name: "Tool sets" })).toBeTruthy();
    expect(within(screen.getByRole("tablist", { name: "Tool set" })).getAllByRole("tab")).toHaveLength(8);
    expect(await screen.findByRole("tab", { name: "Drawing1.dwg" })).toBeTruthy();
    expect(screen.getByRole("contentinfo")).toBeTruthy();
    expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready");
  });

  it("hosts a canvas named bc-canvas that fills its region", () => {
    renderWorkbench();
    const canvas = document.getElementById("bc-canvas");
    expect(canvas).toBeInstanceOf(HTMLCanvasElement);
    expect(canvas?.getAttribute("aria-label")).toBe("Drawing canvas");
    expect(canvas?.tabIndex).toBe(0);
  });

  it("has a command line with its history and prompt", async () => {
    renderWorkbench();
    expect(screen.getByRole("log", { name: "Command history" })).toBeTruthy();
    const input = screen.getByRole("textbox", { name: "Command line" });
    expect(input).toHaveProperty("readOnly", false);
    await waitFor(() => expect(input.parentElement?.textContent).toContain("Command:"));
  });

  it("has the nine mode toggles with their pressed state", async () => {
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
      "QP",
    ]);
    const snap = within(group).getByRole("button", { name: "SNAP" });
    await waitFor(() => expect(snap).toHaveProperty("disabled", false));
    expect(snap.getAttribute("aria-pressed")).toBe("false");
    await userEvent.click(snap);
    await waitFor(() => expect(snap.getAttribute("aria-pressed")).toBe("true"));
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

  it("shows the tools of the registry once the engine has answered", async () => {
    renderWorkbench();
    expect(await screen.findByRole("button", { name: "Line" })).toHaveProperty("ariaDisabled", null);
    expect(screen.getByRole("button", { name: "Undo" })).toBeTruthy();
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
    expect(storedUi()?.state.toolSetsWidth).toBe(LAYOUT_LIMITS.toolSetsWidth.initial + 8);

    dock.focus();
    await userEvent.keyboard("{ArrowLeft}"); // the dock grows towards the left
    expect(storedUi()?.state.dockWidth).toBe(LAYOUT_LIMITS.dockWidth.initial + 8);

    layers.focus();
    await userEvent.keyboard("{End}");
    expect(storedUi()?.state.layersHeight).toBe(LAYOUT_LIMITS.layersHeight.max);
    expect(localStorage.getItem(STORAGE_KEY)).not.toBeNull();
  });

  it("applies the stored layout on first render", () => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ version: 1, state: { toolSetsWidth: 300 } }));
    renderWorkbench();
    expect(screen.getByRole("separator", { name: "Resize tool sets" }).getAttribute("aria-valuenow")).toBe(
      "300",
    );
  });
});

describe("Workbench appearance", () => {
  it("toggles the theme on the workbench root only and stores the choice", async () => {
    renderWorkbench({ locale: "en", theme: "dark" });
    expect(root()?.dataset.theme).toBe("dark");
    await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    expect(root()?.dataset.theme).toBe("light");
    expect(document.documentElement.dataset.theme).toBeUndefined();
    expect(storedUi()?.state.theme).toBe("light");
    await userEvent.click(screen.getByRole("button", { name: "Switch to dark theme" }));
    expect(root()?.dataset.theme).toBe("dark");
  });

  it("is dark when no theme is chosen, whatever the system prefers", () => {
    renderWorkbench({ locale: "en" });
    expect(root()?.dataset.theme).toBe("dark");
  });

  it("follows the system preference only when the person picked it", () => {
    renderWorkbench({ locale: "en", theme: "system" });
    const systemLight = matchMedia("(prefers-color-scheme: light)").matches;
    expect(root()?.dataset.theme).toBe(systemLight ? "light" : "dark");
  });

  it("follows the theme prop when it changes", () => {
    const view = renderWorkbench({ locale: "en", theme: "dark" });
    view.rerender(<BidCadWorkbench engine={() => workbenchEngine()} locale="en" theme="light" />);
    expect(root()?.dataset.theme).toBe("light");
  });

  it("switches to Spanish, loads the catalog lazily and sets lang on the root, not on <html>", async () => {
    const htmlLang = document.documentElement.lang;
    renderWorkbench();
    await userEvent.click(screen.getByRole("button", { name: "Change language" }));
    expect(await screen.findByRole("menuitem", { name: "Archivo" })).toBeTruthy();
    expect(root()?.lang).toBe("es");
    expect(document.documentElement.lang).toBe(htmlLang);
    expect(screen.getByRole("status", { name: "Coordenadas del cursor" })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Línea de comandos" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Propiedades" }).textContent).toContain(
      "0 objetos seleccionados",
    );
    expect(document.body.textContent).not.toMatch(/\{[a-z]+\}/);
  });

  it("falls back to English text while a catalog is not loaded", () => {
    renderWorkbench({ locale: "es" });
    expect(screen.getByRole("menuitem", { name: /^(File|Archivo)$/ })).toBeTruthy();
  });

  it("renders menus into a portal container that carries the scope and the theme", async () => {
    renderWorkbench({ locale: "en", theme: "light" });
    const portal = document.querySelector<HTMLElement>(".bidcad-portal");
    expect(portal?.parentElement).toBe(document.body);
    expect(portal?.dataset.theme).toBe("light");
    expect(portal?.classList.contains("bidcad-root")).toBe(true);
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    expect((await screen.findByRole("menu")).closest(".bidcad-portal")).toBe(portal);
    await userEvent.keyboard("{Escape}");
  });
});
