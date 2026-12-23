import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { act } from "react";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { MENU_COMMANDS, workbenchEngine } from "../../../test/engine.ts";
import { DIALOG_TIMEOUT, findDialog, resetStorage, storedUi } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { STORAGE_KEY } from "../../state/ui.ts";

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

const start = () => renderWithEngine(workbenchEngine({ commands: MENU_COMMANDS }));
const button = (name: string) => screen.getByRole("button", { name });
const gone = (name: string) => expect(screen.queryByRole("button", { name })).toBeNull();
const focused = (name: string) => waitFor(() => expect(document.activeElement).toBe(button(name)));
const tools = () => screen.queryByRole("complementary", { name: "Tool sets" });
const palettes = () => screen.queryByRole("complementary", { name: "Palettes" });
const properties = () => screen.queryByRole("region", { name: "Properties" });
const layers = () => screen.queryByRole("tab", { name: "Layers palette" });
const statusBar = () => screen.queryByRole("button", { name: "ORTHO" });
/** The button of the status bar, or the one over the drawing. */
const onlyButton = () => button("Only the drawing");
const canvasWidth = () => screen.getByTestId("canvas-host").clientWidth;

async function menu(item: string) {
  await userEvent.click(screen.getByRole("menuitem", { name: "View" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Panels" }));
  return screen.findByRole(item === "Show All Panels" ? "menuitem" : "menuitemcheckbox", {
    name: new RegExp(`^${item}`),
  });
}

describe("closing and reopening each region", () => {
  it("closes the tools to a strip that opens them, the keyboard going from one button to the other", async () => {
    await start();
    const before = canvasWidth();
    await userEvent.click(button("Close the tools"));
    expect(tools()).toBeNull();
    await focused("Open Tools");
    expect(button("Open Tools").textContent).toBe("Tools");
    await waitFor(() => expect(canvasWidth()).toBeGreaterThan(before + 150));
    await userEvent.keyboard("{Enter}");
    expect(tools()).not.toBeNull();
    await focused("Close the tools");
    await waitFor(() => expect(canvasWidth()).toBe(before));
  });

  it("narrows the tools to one column of icons and widens them again", async () => {
    await start();
    await userEvent.click(button("Show the tools as icons only"));
    const rail = screen.getByRole("navigation", { name: "Tool sets" });
    expect(tools()).toBeNull();
    expect(within(rail).getByRole("button", { name: "Draw tools" })).toBeTruthy();
    await focused("Show the tool names");
    await userEvent.keyboard("{Enter}");
    expect(tools()).not.toBeNull();
    await focused("Show the tools as icons only");
  });

  it("closes the dock to a strip with a tab for the layers and one for the properties", async () => {
    await start();
    await userEvent.click(button("Close the palettes"));
    expect(palettes()).toBeNull();
    await focused("Open Layers");
    await userEvent.click(button("Open Properties"));
    expect(palettes()).not.toBeNull();
    await focused("Hide properties");
  });

  it("closes the layers and the properties each to its title, and the dock when both would be", async () => {
    await start();
    await userEvent.click(button("Hide layers and blocks"));
    expect(layers()).toBeNull();
    expect(properties()).not.toBeNull();
    await focused("Show layers and blocks");
    await userEvent.keyboard("{Enter}");
    expect(layers()).not.toBeNull();
    await focused("Hide layers and blocks");

    await userEvent.click(button("Hide properties"));
    expect(properties()).toBeNull();
    await focused("Show properties");
    await userEvent.click(button("Hide layers and blocks"));
    // Nothing left to show: the dock goes, and its strip brings back what is asked for.
    expect(palettes()).toBeNull();
    await userEvent.click(button("Open Properties"));
    expect(properties()).not.toBeNull();
    expect(layers()).toBeNull();
  });

  it("shrinks the command line to one line and grows it again, keeping the scale of the drawing", async () => {
    const { engine } = await start();
    const height = () => screen.getByTestId("canvas-host").clientHeight;
    const before = height();
    await userEvent.click(button("Shrink to one line"));
    await focused("Show the history lines");
    const box = screen.getByRole("textbox", { name: "Command line" }).parentElement as HTMLElement;
    // One row, which does not reach up over the drawing.
    expect(box.getBoundingClientRect().top).toBeGreaterThanOrEqual(
      screen.getByTestId("canvas-host").getBoundingClientRect().bottom,
    );
    await waitFor(() => expect(height()).toBeGreaterThan(before + 30));
    // A taller canvas shows the same scale: the view is taller by the same measure.
    await waitFor(() => expect(engine.callsOf("view.zoom").length).toBe(1));
    const zoom = engine.callsOf("view.zoom")[0]?.params as { factor: number; half: string };
    expect(zoom.half).toBe("plan");
    expect(zoom.factor).toBeCloseTo(before / height(), 5);
    await userEvent.click(button("Show the history lines"));
    await focused("Shrink to one line");
    await waitFor(() => expect(engine.callsOf("view.zoom").length).toBe(2));
  });

  it("leaves the view alone when only the window changes, or a panel changes the width", async () => {
    const { engine } = await start();
    await userEvent.click(button("Close the tools"));
    await waitFor(() => expect(engine.callsOf("input.resize").length).toBeGreaterThan(1));
    await page.viewport(1500, 900);
    await userEvent.click(button("Open Tools"));
    await waitFor(() => expect(tools()).not.toBeNull());
    expect(engine.callsOf("view.zoom")).toEqual([]);
  });

  it("closes by the keyboard from a splitter", async () => {
    await start();
    const splitter = screen.getByRole("separator", { name: "Resize palettes" });
    splitter.focus();
    await userEvent.keyboard("{Enter}");
    expect(palettes()).toBeNull();
    await focused("Open Layers");
  });
});

describe("remembering what was closed", () => {
  it("comes back as it was left", async () => {
    await start();
    await userEvent.click(button("Close the tools"));
    await userEvent.click(button("Hide properties"));
    await userEvent.click(button("Shrink to one line"));
    expect(storedUi()?.state).toMatchObject({
      regions: { tools: false, dock: true, properties: false, commandHistory: false },
    });
    cleanup();
    await start();
    expect(tools()).toBeNull();
    expect(properties()).toBeNull();
    expect(button("Open Tools")).toBeTruthy();
    expect(button("Show properties")).toBeTruthy();
    expect(button("Show the history lines")).toBeTruthy();
    // Nothing takes the keyboard just because it was closed last time.
    expect(document.activeElement).not.toBe(button("Open Tools"));
  });

  it("opens everything when what is stored makes no sense", async () => {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        version: 3,
        state: { regions: "none", onlyDrawing: "yes", toolsNarrow: 1, shrunkPanels: 7 },
      }),
    );
    await start();
    expect(tools()).not.toBeNull();
    expect(layers()).not.toBeNull();
    expect(properties()).not.toBeNull();
    expect(statusBar()).not.toBeNull();
    gone("Show the history lines");
  });
});

describe("only the drawing", () => {
  it("puts everything else out of sight and brings back exactly what was open", async () => {
    await start();
    await userEvent.click(button("Close the tools"));
    const before = canvasWidth();
    await userEvent.click(onlyButton());
    expect(palettes()).toBeNull();
    expect(statusBar()).toBeNull();
    expect(screen.queryByRole("menubar")).toBeNull();
    gone("Open Tools");
    await waitFor(() => expect(canvasWidth()).toBeGreaterThan(before + 250));
    expect(canvasWidth()).toBe(window.innerWidth);
    // The view switch stays, and the keyboard is on the way back.
    expect(screen.getByRole("group", { name: "View mode" })).toBeTruthy();
    await focused("Only the drawing");
    expect(onlyButton().getAttribute("aria-pressed")).toBe("true");
    await userEvent.keyboard("{Enter}");
    expect(palettes()).not.toBeNull();
    expect(statusBar()).not.toBeNull();
    expect(button("Open Tools")).toBeTruthy();
    await focused("Only the drawing");
    expect(onlyButton().getAttribute("aria-pressed")).toBe("false");
  });

  it("switches with Ctrl+0 and leaves with Esc when no command runs", async () => {
    const { engine, input } = await start();
    input.focus();
    await userEvent.keyboard("{Control>}0{/Control}");
    expect(statusBar()).toBeNull();
    await userEvent.keyboard("{Control>}0{/Control}");
    expect(statusBar()).not.toBeNull();
    await userEvent.keyboard("{Control>}0{/Control}");

    // A running command takes the Esc for itself.
    act(() => engine.pushDelta({ running: "LINE" }));
    await userEvent.keyboard("{Escape}");
    expect(statusBar()).toBeNull();
    act(() => engine.pushDelta({ running: null }));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(statusBar()).not.toBeNull());
  });

  it("shows the command line only while it has something in it", async () => {
    const { input } = await start();
    const line = () => input.closest("[data-bc-context='commandLine'] > div") as HTMLElement;
    await userEvent.click(onlyButton());
    await waitFor(() => expect(getComputedStyle(line()).opacity).toBe("0"));
    // The lower edge of the drawing is the drawing's again: nothing unseen takes the pointer there.
    const box = input.getBoundingClientRect();
    expect(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)?.id).toBe("bc-canvas");
    const height = screen.getByTestId("canvas-host").clientHeight;
    fireEvent.focus(input);
    input.focus();
    await userEvent.keyboard("li");
    await waitFor(() => expect(getComputedStyle(line()).opacity).toBe("1"));
    // It lies over the drawing: the drawing does not move for it.
    expect(screen.getByTestId("canvas-host").clientHeight).toBe(height);
    // The first Esc gives up what was typed, the next one leaves.
    await userEvent.keyboard("{Escape}");
    expect(statusBar()).toBeNull();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(statusBar()).not.toBeNull());
  });
});

describe("View > Panels", () => {
  it("marks what is open, closes and opens it, and shows all panels", async () => {
    await start();
    const item = await menu("Tools$");
    expect(item.getAttribute("aria-checked")).toBe("true");
    await userEvent.click(item);
    await waitFor(() => expect(tools()).toBeNull());
    expect((await menu("Tools$")).getAttribute("aria-checked")).toBe("false");
    await userEvent.keyboard("{Escape}{Escape}");

    await userEvent.click(await menu("Properties"));
    await waitFor(() => expect(properties()).toBeNull());
    await userEvent.click(await menu("Show All Panels"));
    await waitFor(() => expect(tools()).not.toBeNull());
    expect(properties()).not.toBeNull();
  });

  it("switches to only the drawing and names its keys", async () => {
    await start();
    const item = await menu("Only the Drawing");
    expect(item.textContent).toContain("Ctrl+0");
    await userEvent.click(item);
    await waitFor(() => expect(statusBar()).toBeNull());
    await focused("Only the drawing");
  });
});

describe("keyboard shortcuts dialog", () => {
  it("lists the key of only the drawing", async () => {
    await start();
    await userEvent.click(screen.getByRole("menuitem", { name: "Tools" }));
    await userEvent.click(
      await screen.findByRole("menuitem", { name: /Keyboard Shortcuts/ }, { timeout: DIALOG_TIMEOUT }),
    );
    const dialog = await findDialog(/Keyboard Shortcuts/);
    const search = within(dialog).getByRole("textbox", { name: "Search" });
    await userEvent.type(search, "Only the drawing");
    expect(await within(dialog).findByText("Ctrl+0")).toBeTruthy();
  });
});
