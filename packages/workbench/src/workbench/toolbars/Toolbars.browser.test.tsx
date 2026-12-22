import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { command, workbenchEngine } from "../../../test/engine.ts";
import { findDialog, resetStorage } from "../../../test/helpers.ts";
import { newCalls, paramsOf, renderWithEngine } from "../../../test/render.tsx";

beforeEach(() => resetStorage());

const REGISTRY = [
  command("line", "Line", { menu: ["Draw", "Line"] }),
  command("circle", "Circle", { menu: ["Draw", "Circle", "Center, Radius"] }),
  command("move", "Move", { menu: ["Modify", "Move"] }),
  command("erase", "Erase", {
    menu: ["Modify", "Erase"],
    enabled: false,
    disabledReason: "nothing selected",
    shortcut: "Delete",
  }),
  command("zoom.extents", "Zoom Extents", { menu: ["View", "Zoom", "Extents"] }),
  command("u", "Undo", { shortcut: "Cmd+Z", interactive: false }),
  command("redo", "Redo", {
    shortcut: "Cmd+Shift+Z",
    interactive: false,
    enabled: false,
    disabledReason: "nothing to redo",
  }),
  command("plot", "Print...", { shortcut: "Cmd+P", menu: ["File", "Print..."] }),
];

function start(commands = REGISTRY) {
  return renderWithEngine(workbenchEngine({ commands }));
}

const toolSets = () => within(screen.getByRole("complementary", { name: "Tool sets" }));
const quick = () => within(screen.getByRole("toolbar", { name: "Quick access toolbar" }));

describe("tool sets", () => {
  it("has the eight tool sets of a drafting workbench and the 3D one", async () => {
    await start();
    const tabs = within(screen.getByRole("tablist", { name: "Tool set" })).getAllByRole("tab");
    expect(tabs.map((t) => t.textContent)).toEqual([
      "Draw",
      "Modify",
      "Annotate",
      "Layers",
      "Blocks",
      "Properties",
      "Utilities",
      "View",
      "3D",
    ]);
  });

  it("keeps the tabs on one row at a narrow width and scrolls the strip instead of wrapping (QA1-021)", async () => {
    await page.viewport(1440, 900);
    await start();
    const list = screen.getByRole("tablist", { name: "Tool set" });
    // Make the strip as narrow as the default dock (220 px): eight tabs cannot fit, so it has to scroll.
    const panel = screen.getByRole("complementary", { name: "Tool sets" });
    panel.style.width = "220px";
    panel.style.flex = "none";
    const tabs = within(list).getAllByRole("tab");
    const tops = new Set(tabs.map((t) => Math.round(t.getBoundingClientRect().top)));
    expect(tops.size).toBe(1);
    expect(list.scrollWidth).toBeGreaterThan(list.clientWidth);
    expect(getComputedStyle(list).overflowX).toBe("auto");
    // A tab out of view scrolls in when it is chosen.
    const last = tabs[tabs.length - 1] as HTMLElement;
    await userEvent.click(last);
    const box = last.getBoundingClientRect();
    const strip = list.getBoundingClientRect();
    expect(box.right).toBeLessThanOrEqual(strip.right + 1);
    expect(box.left).toBeGreaterThanOrEqual(strip.left - 1);
  });

  it("starts the command of a tool", async () => {
    const { engine } = await start();
    await userEvent.click(toolSets().getByRole("button", { name: "Line" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "line" }]));
  });

  it("shows only the tools the registry has, with the icon of each command", async () => {
    await start();
    const buttons = toolSets().getAllByRole("button");
    expect(buttons.map((b) => b.getAttribute("aria-label"))).toEqual(["Line", "Circle"]);
    for (const b of buttons) expect(b.querySelector("svg")).not.toBeNull();
    await userEvent.click(toolSets().getByRole("tab", { name: "Modify" }));
    expect(
      toolSets()
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label")),
    ).toEqual(["Move", "Erase"]);
  });

  it("gives the label, the command id and the shortcut in the tooltip", async () => {
    await start();
    await userEvent.click(toolSets().getByRole("tab", { name: "Modify" }));
    await userEvent.hover(toolSets().getByRole("button", { name: "Erase" }));
    const tip = await screen.findByRole("tooltip");
    expect(tip.textContent).toContain("Erase");
    expect(tip.textContent).toContain("ERASE");
    expect(tip.textContent).toContain("Delete");
    expect(tip.textContent).toContain("nothing selected");
  });

  it("does not run a disabled tool, and says why", async () => {
    const { engine } = await start();
    await userEvent.click(toolSets().getByRole("tab", { name: "Modify" }));
    const erase = toolSets().getByRole("button", { name: "Erase" });
    expect(erase.getAttribute("aria-disabled")).toBe("true");
    await userEvent.click(erase);
    expect(paramsOf(engine, "cmd.start")).toEqual([]);
    expect(paramsOf(engine, "cmd.execute")).toEqual([]);
  });

  it("starts view commands from the View set", async () => {
    const { engine } = await start();
    await userEvent.click(toolSets().getByRole("tab", { name: "View" }));
    await userEvent.click(toolSets().getByRole("button", { name: "Zoom Extents" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "zoom.extents" }]));
  });

  it("waits for the registry instead of showing dead tools", async () => {
    await start([]);
    expect(await screen.findAllByText("Waiting for the drawing engine…")).not.toHaveLength(0);
    expect(toolSets().queryAllByRole("button")).toHaveLength(0);
  });
});

describe("quick access toolbar", () => {
  it("has New, Open, Save, Save As, Undo, Redo and Plot", async () => {
    await start();
    expect(
      quick()
        .getAllByRole("button")
        .map((b) => b.getAttribute("aria-label")),
    ).toEqual(["New", "Open", "Save", "Save As", "Undo", "Redo", "Plot"]);
  });

  it("runs the file actions and the commands", async () => {
    const { engine } = await start();
    await userEvent.click(quick().getByRole("button", { name: "New" }));
    await waitFor(() => expect(newCalls(engine)).toEqual([{ locale: expect.stringMatching(/^en/) }]));
    await userEvent.click(quick().getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "u" }]));
    // Plot opens the Plot dialog (its file is made in the export worker), not the command's JSON form.
    await userEvent.click(quick().getByRole("button", { name: "Plot" }));
    expect(await findDialog("Plot")).toBeTruthy();
    expect(paramsOf(engine, "cmd.start")).toEqual([{ name: "u" }]);
    // Only New ran as the engine's JSON form (see above); nothing else went through it but the lists the Plot
    // dialog reads to offer plotters and plot style tables.
    // The missing-fonts check runs by itself a moment after a drawing opens: not this toolbar's doing.
    const ran = (paramsOf(engine, "cmd.execute") as Array<{ id: string }>).map((c) => c.id);
    expect(ran.filter((id) => id !== "fonts")).toEqual(["new", "plottermanager", "stylesmanager"]);
  });

  it("opens the Save As dialog from its button", async () => {
    await start();
    await userEvent.click(quick().getByRole("button", { name: "Save As" }));
    expect(await findDialog()).toBeTruthy();
  });

  it("disables Redo as the registry says and shows the reason", async () => {
    const { engine } = await start();
    const redo = quick().getByRole("button", { name: "Redo" });
    expect(redo.getAttribute("aria-disabled")).toBe("true");
    await userEvent.hover(redo);
    expect((await screen.findByRole("tooltip")).textContent).toContain("nothing to redo");
    await userEvent.click(redo);
    expect(paramsOf(engine, "cmd.execute")).toEqual([]);
  });

  it("leaves Plot out when the engine has no such command", async () => {
    await start(REGISTRY.filter((c) => c.id !== "plot"));
    expect(quick().queryByRole("button", { name: "Plot" })).toBeNull();
  });
});
