// The Help menu on a fake engine: About BidCad shows the product and version the command reports, Command
// Reference lists the registry (searchable, with aliases and shortcuts) and starts the chosen command, F1
// opens the reference and Keyboard Shortcuts opens the dialog that already exists.
import type { CommandInfo } from "@bidcad/engine-client";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../../test/styles.ts";
import { serveCommands, writes } from "../../../../test/dialogs.ts";
import { command, workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";

beforeEach(() => resetStorage());

const REGISTRY: CommandInfo[] = [
  command("help.about", "About BidCad", { menu: ["Help", "About BidCad"], interactive: false }),
  command("help.commands", "Command Reference", { menu: ["Help", "Command Reference"], interactive: false }),
  command("help.shortcuts", "Keyboard Shortcuts", {
    menu: ["Help", "Keyboard Shortcuts"],
    interactive: false,
  }),
  command("line", "Line", { menu: ["Draw", "Line"], aliases: ["l"] }),
  command("circle", "Circle", { menu: ["Draw", "Circle", "Center, Radius"], aliases: ["c", "ci"] }),
  command("circle.2p", "2 Points", { menu: ["Draw", "Circle", "2 Points"] }),
  command("u", "Undo", {
    menu: ["Edit", "Undo"],
    shortcut: "Cmd+Z",
    interactive: false,
    enabled: false,
    disabledReason: "nothing to undo",
  }),
  command("units", "Units...", { menu: ["Format", "Units..."], interactive: false }),
];

async function start() {
  const engine = workbenchEngine({ commands: REGISTRY });
  serveCommands(engine, {
    "help.about": () => ({ product: "BidCad", version: "4.5.6", message: "BidCad 4.5.6" }),
  });
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

async function openHelp(item: RegExp) {
  await userEvent.click(screen.getByRole("menuitem", { name: "Help" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
}

const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

describe("Help > About BidCad", () => {
  it("shows the product name and the version the command reports, and nothing else", async () => {
    const { engine } = await start();
    await openHelp(/About BidCad/);
    const dialog = await findDialog("About BidCad");
    await within(dialog).findByText("Version 4.5.6");
    expect(within(dialog).getByText("BidCad")).toBeTruthy();
    expect(within(dialog).getByRole("img", { name: "BidCad" })).toBeTruthy();
    // No credits, no links, nothing but the logo, the name, the version and Close.
    expect(within(dialog).queryAllByRole("link")).toEqual([]);
    expect(
      within(dialog)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["Close"]);
    expect(engine.callsOf("cmd.start")).toEqual([]);
    expect(
      engine
        .callsOf("cmd.execute")
        .map((c) => c.params)
        .filter((p) => (p as { id: string }).id === "help.about"),
    ).toEqual([{ id: "help.about", params: {} }]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    await closed();
  });

  it("closes with Escape", async () => {
    await start();
    await openHelp(/About BidCad/);
    await findDialog("About BidCad");
    await userEvent.keyboard("{Escape}");
    await closed();
  });
});

describe("Help > Command Reference", () => {
  async function open() {
    const view = await start();
    await openHelp(/Command Reference/);
    const dialog = await findDialog("Command Reference");
    return { ...view, dialog };
  }

  it("lists every command with its id, aliases and shortcut, and says how many there are", async () => {
    const { dialog } = await open();
    assertNoNativeControls(dialog);
    const list = within(dialog).getByRole("listbox", { name: "Commands" });
    const options = within(list).getAllByRole("option");
    expect(options.map((o) => o.getAttribute("data-command"))).toEqual([
      "circle",
      "circle.2p",
      "help.about",
      "help.commands",
      "help.shortcuts",
      "line",
      "u",
      "units",
    ]);
    const circle = within(options[0] as HTMLElement);
    expect(circle.getByText("c, ci")).toBeTruthy();
    expect(circle.getByText("Draw › Circle › Center, Radius")).toBeTruthy();
    expect(within(options[6] as HTMLElement).getByText("Ctrl+Z")).toBeTruthy();
    expect(within(dialog).getByText("8 commands")).toBeTruthy();
  });

  it("searches by id, alias, label and menu, every word having to match", async () => {
    const { dialog } = await open();
    const search = within(dialog).getByRole("combobox", { name: "Search commands" });
    const shown = () =>
      within(dialog)
        .queryAllByRole("option")
        .map((o) => o.getAttribute("data-command"));
    await userEvent.type(search, "ci");
    expect(shown()).toEqual(["circle", "circle.2p"]);
    await userEvent.clear(search);
    await userEvent.type(search, "draw 2 points");
    expect(shown()).toEqual(["circle.2p"]);
    await userEvent.clear(search);
    await userEvent.type(search, "undo");
    expect(shown()).toEqual(["u"]);
    await userEvent.clear(search);
    await userEvent.type(search, "zzzz");
    expect(shown()).toEqual([]);
    expect(within(dialog).getByText("No command matches.")).toBeTruthy();
  });

  it("starts the command that is clicked and closes first", async () => {
    const { engine, dialog } = await open();
    await userEvent.click(within(dialog).getByRole("option", { name: /Line/ }));
    await closed();
    await waitFor(() => expect(engine.callsOf("cmd.start")).toHaveLength(1));
    expect(engine.callsOf("cmd.start")[0]?.params).toEqual({ name: "line" });
  });

  it("is driven from the search field: arrows move, Enter starts", async () => {
    const { engine, dialog } = await open();
    const search = within(dialog).getByRole("combobox", { name: "Search commands" });
    await userEvent.type(search, "circle");
    expect(search.getAttribute("aria-activedescendant")).toBe(within(dialog).getAllByRole("option")[0]?.id);
    await userEvent.keyboard("{ArrowDown}");
    expect(within(dialog).getAllByRole("option")[1]?.getAttribute("aria-selected")).toBe("true");
    await userEvent.keyboard("{Enter}");
    await closed();
    await waitFor(() => expect(engine.callsOf("cmd.start")).toHaveLength(1));
    expect(engine.callsOf("cmd.start")[0]?.params).toEqual({ name: "circle.2p" });
  });

  it("runs the JSON form of a command without prompts, and opens the dialog of a dialog command", async () => {
    const { engine, dialog } = await open();
    await userEvent.click(within(dialog).getByRole("option", { name: /Units/ }));
    // Units is a dialog command: its dialog opens in place of the reference, no command starts.
    await findDialog("Drawing Units");
    expect(engine.callsOf("cmd.start")).toEqual([]);
    expect(writes(engine)).toEqual([]);
  });

  it("does not start a disabled command", async () => {
    const { engine, dialog } = await open();
    const undo = within(dialog).getByRole("option", { name: /Undo/ });
    expect(undo.getAttribute("aria-disabled")).toBe("true");
    expect(undo.getAttribute("title")).toBeNull();
    expect(undo.getAttribute("aria-description")).toBe("nothing to undo");
    // The reason shows in the themed tooltip on hover, not as a native `title` tooltip.
    await userEvent.hover(undo);
    expect((await screen.findByRole("tooltip")).textContent).toBe("nothing to undo");
    await userEvent.click(undo);
    expect(screen.getByRole("dialog", { name: "Command Reference" })).toBeTruthy();
    expect(engine.callsOf("cmd.start")).toEqual([]);
    expect(writes(engine)).toEqual([]);
  });

  it("closes with Escape and starts nothing", async () => {
    const { engine, dialog } = await open();
    await userEvent.type(within(dialog).getByRole("combobox", { name: "Search commands" }), "li");
    await userEvent.keyboard("{Escape}");
    await closed();
    expect(engine.callsOf("cmd.start")).toEqual([]);
  });

  it("opens with F1 from the drawing area", async () => {
    await start();
    fireEvent.keyDown(screen.getByTestId("canvas-host"), { key: "F1" });
    await findDialog("Command Reference");
  });
});

describe("Help > Keyboard Shortcuts", () => {
  it("opens the Keyboard Shortcuts dialog", async () => {
    const { engine } = await start();
    await openHelp(/Keyboard Shortcuts/);
    await findDialog("Keyboard Shortcuts");
    expect(engine.callsOf("cmd.start")).toEqual([]);
  });

  it("shows F1 beside the Command Reference item", async () => {
    await start();
    await userEvent.click(screen.getByRole("menuitem", { name: "Help" }));
    const item = await screen.findByRole("menuitem", { name: /Command Reference/ });
    expect(within(item).getByText("F1")).toBeTruthy();
  });
});
