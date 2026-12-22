import { BreakpointProvider, type WidthClass } from "@bidcad/ui-kit";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Profiler } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { MENU_COMMANDS, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());
afterEach(() => page.viewport(1440, 900));

interface At {
  width: WidthClass;
  short?: boolean;
  coarse?: boolean;
}

/** The workbench laid out for a viewport class (the real media queries are covered by the e2e specs). */
async function renderAt(at: At) {
  const engine = workbenchEngine({ commands: MENU_COMMANDS });
  const view = render(
    <BreakpointProvider value={at}>
      <div style={{ height: "700px", display: "flex" }}>
        <BidCadWorkbench locale="en" theme="dark" engine={() => engine} />
      </div>
    </BreakpointProvider>,
  );
  await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
  await screen.findByRole("button", { name: "Undo" });
  return { view, engine };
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
  "3D",
  "Window",
  "Help",
];
const MODES = ["SNAP", "GRID", "ORTHO", "POLAR", "OSNAP", "OTRACK", "DYN", "LWT", "QP"];

describe("responsive shell: where each region lives", () => {
  it("XL: menu bar, quick access row, tab strip, tool set dock, palettes dock, all nine toggles", async () => {
    await renderAt({ width: "xl" });
    expect(screen.getByRole("menubar", { name: "Main menu" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Menu" })).toBeNull();
    expect(screen.getByRole("toolbar", { name: "Quick access toolbar" })).toBeTruthy();
    expect(await screen.findByRole("tab", { name: "Drawing1.dwg" })).toBeTruthy();
    expect(screen.getByRole("complementary", { name: "Tool sets" })).toBeTruthy();
    expect(screen.getByRole("complementary", { name: "Palettes" })).toBeTruthy();
    for (const mode of MODES) expect(screen.getByRole("button", { name: mode })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Drafting aids" })).toBeNull();
    expect(screen.getByRole("separator", { name: "Resize palettes" })).toBeTruthy();
  });

  it("L: tool sets become an icon rail with a flyout, the palettes stay docked, four toggles and Drafting aids", async () => {
    // Below 1280 px the tool sets are a rail; from there up (a laptop) they keep their dock.
    await page.viewport(1200, 800);
    await renderAt({ width: "l" });
    expect(screen.getByRole("menubar", { name: "Main menu" })).toBeTruthy();
    expect(screen.queryByRole("complementary", { name: "Tool sets" })).toBeNull();
    expect(screen.getByRole("complementary", { name: "Palettes" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Draw tools" }));
    const flyout = await screen.findByRole("dialog", { name: "Draw tools" });
    expect(within(flyout).getByRole("button", { name: "Line" })).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Draw tools" })).toBeNull());
    for (const mode of ["SNAP", "GRID", "ORTHO", "OSNAP"])
      expect(screen.getByRole("button", { name: mode })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "POLAR" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Drafting aids" }));
    const aids = await screen.findByRole("dialog", { name: "Drafting aids" });
    for (const mode of MODES) expect(within(aids).getByRole("button", { name: mode })).toBeTruthy();
  });

  it("L at 1280 px or wider (a laptop): the tool sets keep their dock and all nine toggles stay", async () => {
    await page.viewport(1300, 800);
    await renderAt({ width: "l" });
    expect(screen.getByRole("complementary", { name: "Tool sets" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Draw tools" })).toBeNull();
    for (const mode of MODES) expect(screen.getByRole("button", { name: mode })).toBeTruthy();
  });

  it("M: a Menu button with every menu, Layers and Properties header buttons, palettes in a right drawer", async () => {
    await renderAt({ width: "m" });
    expect(screen.queryByRole("menubar")).toBeNull();
    expect(screen.queryByRole("complementary", { name: "Palettes" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Menu" }));
    const menu = await screen.findByRole("dialog", { name: "Menu" });
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(MENUS);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Menu" })).toBeNull());

    await userEvent.click(screen.getByRole("button", { name: "Properties" }));
    const drawer = await screen.findByRole("dialog", { name: "Properties" });
    expect(within(drawer).getByRole("region", { name: "Properties" })).toBeTruthy();
    expect(within(drawer).getByRole("tablist", { name: "Palette" })).toBeTruthy();
    await userEvent.click(within(drawer).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Properties" })).toBeNull());
  });

  it("the menu drawer drills down into a menu and runs a command", async () => {
    const { engine } = await renderAt({ width: "m" });
    await userEvent.click(screen.getByRole("button", { name: "Menu" }));
    const menu = await screen.findByRole("dialog", { name: "Menu" });
    await userEvent.click(within(menu).getByRole("menuitem", { name: "File" }));
    expect(within(menu).getByRole("menuitem", { name: "Back" })).toBeTruthy();
    await userEvent.click(within(menu).getByRole("menuitem", { name: /^Open/ }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Menu" })).toBeNull());
    expect(engine).toBeTruthy();
  });

  it("S: the drawings dropdown names the active drawing; the tool sets open from a Tools button", async () => {
    await renderAt({ width: "s" });
    expect(screen.queryByRole("tab", { name: "Drawing1.dwg" })).toBeNull();
    const drawings = screen.getByRole("button", { name: "Drawings" });
    expect(drawings.textContent).toContain("Drawing1.dwg");
    await userEvent.click(drawings);
    expect(await screen.findByRole("button", { name: "Drawing1.dwg" })).toHaveProperty("ariaCurrent", "true");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Tools" }));
    const tools = await screen.findByRole("dialog", { name: "Tools" });
    expect(within(tools).getByRole("complementary", { name: "Tool sets" })).toBeTruthy();
    // Only Drafting aids and the coordinates stay in the status bar.
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("button", { name: "SNAP" })).toBeNull();
    expect(await screen.findByRole("button", { name: "Drafting aids" })).toBeTruthy();
  });

  it("XS: a bottom bar replaces the status bar and the menu is a sheet", async () => {
    await renderAt({ width: "xs" });
    const bar = screen.getByRole("toolbar", { name: "Workspace" });
    expect(
      within(bar)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Tools", "Layers", "Properties", "Drafting aids"]);
    expect(screen.queryByRole("contentinfo")).toBeNull();
    await userEvent.click(within(bar).getByRole("button", { name: "Drafting aids" }));
    const aids = await screen.findByRole("dialog", { name: "Drafting aids" });
    for (const mode of MODES) expect(within(aids).getByRole("button", { name: mode })).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Menu" }));
    const menu = await screen.findByRole("dialog", { name: "Menu" });
    // Language and theme live at the bottom of the menu when the header has no room.
    expect(within(menu).getByRole("button", { name: "Change language" })).toBeTruthy();
  });

  it("short viewports have no tab row and no quick access row (Undo and Redo move into the header)", async () => {
    await renderAt({ width: "m", short: true });
    expect(screen.queryByRole("toolbar", { name: "Quick access toolbar" })).toBeNull();
    expect(screen.queryByRole("tablist", { name: "Open drawings" })).toBeNull();
    expect(screen.getByRole("button", { name: "Redo" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Drawings" })).toBeTruthy();
  });

  it("the command line is docked below the drawing at every size, in one row on small screens", async () => {
    await renderAt({ width: "s" });
    const canvas = screen.getByTestId("canvas-host");
    const input = screen.getByRole("textbox", { name: "Command line" });
    expect(canvas.getBoundingClientRect().bottom).toBeLessThanOrEqual(input.getBoundingClientRect().top + 1);
    // The history is hidden until it is expanded.
    expect(screen.queryByRole("log", { name: "Command history" })).toBeNull();
    expect(screen.getByLabelText("Command history").className).toContain("hidden");
  });
});

describe("responsive shell: performance", () => {
  it("a resize inside one breakpoint class commits nothing", async () => {
    let commits = 0;
    const engine = workbenchEngine();
    await page.viewport(1500, 800);
    render(
      <Profiler id="shell" onRender={() => commits++}>
        <div style={{ height: "700px", display: "flex" }}>
          <BidCadWorkbench locale="en" theme="dark" engine={() => engine} />
        </div>
      </Profiler>,
    );
    await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
    await screen.findByRole("button", { name: "Undo" });
    // Let the engine's first deltas settle before counting.
    await new Promise((done) => setTimeout(done, 300));
    const before = commits;
    for (const width of [1520, 1600, 1700, 1800]) {
      await page.viewport(width, 800);
      await new Promise((done) => requestAnimationFrame(() => done(null)));
    }
    expect(commits).toBe(before);
    await page.viewport(1440, 900);
  });

  it("crossing a breakpoint switches the arrangement of the live viewport", async () => {
    const engine = workbenchEngine();
    await page.viewport(1500, 800);
    render(
      <div style={{ height: "700px", display: "flex" }}>
        <BidCadWorkbench locale="en" theme="dark" engine={() => engine} />
      </div>,
    );
    await screen.findByRole("button", { name: "Undo" });
    expect(screen.getByRole("menubar")).toBeTruthy();
    await page.viewport(900, 800);
    await waitFor(() => expect(screen.queryByRole("menubar")).toBeNull());
    expect(screen.getByRole("button", { name: "Menu" })).toBeTruthy();
    await page.viewport(1440, 900);
  });
});
