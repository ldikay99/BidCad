// The batch A dialogs on a fake engine: each one reads its values from the engine's answers, shows them,
// and sends exactly the commands that follow from what was edited (OK and Apply), nothing when cancelled.
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { DIALOG_REGISTRY, PROFILE, serveCommands, writes } from "../../../test/dialogs.ts";
import { workbenchEngine } from "../../../test/engine.ts";
import { findDialog, findMenuItem, resetStorage, storedUi } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { layer, tablesOf } from "../../../test/tables.ts";

beforeEach(() => resetStorage());

async function start(configure: (engine: FakeEngine) => void = () => undefined) {
  const engine = workbenchEngine({ commands: DIALOG_REGISTRY });
  serveCommands(engine);
  configure(engine);
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

/** Opens a menu item and returns its dialog once the engine's values are in it. */
async function openDialog(menu: string, item: RegExp, title: string): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: menu }));
  await userEvent.click(await findMenuItem(item));
  // The first opening of a dialog loads its chunk, which can take a while on a busy machine.
  await findDialog(title);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  return screen.getByRole("dialog", { name: title });
}

async function choose(select: HTMLElement, option: string | RegExp): Promise<void> {
  await userEvent.click(select);
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));
const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

describe("opening the dialogs", () => {
  it("opens a dialog instead of starting the command-line version of its command", async () => {
    const { engine } = await start();
    await openDialog("Format", /Layers/, "Layer Properties Manager");
    expect(engine.callsOf("cmd.start")).toEqual([]);
    expect(writes(engine)).toEqual([]);
  });

  it("closes with Escape and changes nothing", async () => {
    const { engine } = await start();
    await openDialog("Format", /Units/, "Drawing Units");
    await userEvent.keyboard("{Escape}");
    await closed();
    expect(writes(engine)).toEqual([]);
  });
});

describe("Escape in the Layer Properties Manager", () => {
  it("closes it on the first press, with a tooltip showing on the focused button (QA1-016)", async () => {
    const { engine } = await start();
    await openDialog("Format", /Layers/, "Layer Properties Manager");
    // Focus is on the first button of the toolbar, whose tooltip comes up for a keyboard user.
    const first = screen.getByRole("button", { name: "New layer" });
    first.focus();
    await screen.findByRole("tooltip");
    await userEvent.keyboard("{Escape}");
    await closed();
    expect(writes(engine)).toEqual([]);
  });
});

describe("Drawing Units", () => {
  it("shows what the drawing holds and applies the units and the angle direction", async () => {
    const { engine } = await start((e) => serveCommands(e, { units: () => ({}), setvar: () => ({}) }));
    const dialog = await openDialog("Format", /Units/, "Drawing Units");
    const length = within(dialog).getByRole("group", { name: "Length" });
    const angle = within(dialog).getByRole("group", { name: "Angle" });
    expect(
      within(length)
        .getAllByRole("combobox")
        .map((c) => c.textContent),
    ).toEqual(["Decimal", "0.0000"]);
    expect(
      within(angle)
        .getAllByRole("combobox")
        .map((c) => c.textContent),
    ).toEqual(["Decimal degrees", "0"]);
    expect(within(dialog).getByLabelText("Sample output").textContent).toBe("1.500045");
    await choose(within(length).getAllByRole("combobox")[0] as HTMLElement, "Architectural");
    await choose(within(angle).getAllByRole("combobox")[0] as HTMLElement, "Degrees/minutes/seconds");
    await userEvent.click(within(angle).getByRole("checkbox", { name: "Clockwise" }));
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      { id: "units", params: { lunits: 4, luprec: 4, aunits: 1, auprec: 0, insunits: 4 } },
      { id: "setvar", params: { name: "ANGDIR", value: 1 } },
    ]);
  });

  it("asks for the drawing's tables again once applied, so the Properties palette follows (QA1-012)", async () => {
    const { engine } = await start((e) => serveCommands(e, { units: () => ({}), setvar: () => ({}) }));
    const dialog = await openDialog("Format", /Units/, "Drawing Units");
    const before = engine.callsOf("query.tables").length;
    await choose(within(dialog).getAllByRole("combobox")[0] as HTMLElement, "Architectural");
    await ok(dialog);
    await closed();
    await waitFor(() => expect(engine.callsOf("query.tables").length).toBeGreaterThan(before));
  });

  it("does nothing on OK when nothing was edited, and Cancel sends nothing", async () => {
    const { engine } = await start();
    let dialog = await openDialog("Format", /Units/, "Drawing Units");
    await ok(dialog);
    await closed();
    dialog = await openDialog("Format", /Units/, "Drawing Units");
    await choose(within(dialog).getAllByRole("combobox")[0] as HTMLElement, "Scientific");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await closed();
    expect(writes(engine)).toEqual([]);
  });

  it("shows the engine's refusal and stays open", async () => {
    const { engine } = await start((e) => serveCommands(e, { units: () => ({ refuse: "bad units" }) }));
    const dialog = await openDialog("Format", /Units/, "Drawing Units");
    await choose(within(dialog).getAllByRole("combobox")[0] as HTMLElement, "Fractional");
    await ok(dialog);
    expect(await screen.findByRole("alert")).toHaveProperty("textContent", "bad units");
    expect(screen.getByRole("dialog", { name: "Drawing Units" })).toBeTruthy();
    expect(writes(engine)).toHaveLength(1);
  });
});

describe("Drafting Settings", () => {
  it("sends one options call with only the variables that changed", async () => {
    const { engine } = await start((e) => serveCommands(e, { options: () => PROFILE }));
    const dialog = await openDialog("Tools", /Drafting Settings/, "Drafting Settings");
    // Snap and Grid.
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Snap on (F9)" }));
    const gridX = within(dialog).getByRole("textbox", { name: "Grid spacing X" });
    await userEvent.clear(gridX);
    await userEvent.type(gridX, "2");
    // Object Snap: Midpoint on, Endpoint off.
    await userEvent.click(within(dialog).getByRole("tab", { name: "Object Snap" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Midpoint" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Endpoint" }));
    // Polar Tracking.
    await userEvent.click(within(dialog).getByRole("tab", { name: "Polar Tracking" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "Relative to last segment" }));
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      {
        id: "options",
        params: { SNAPMODE: 1, GRIDUNIT: [2, 0.5], POLARMODE: 1, OSMODE: (4133 & ~1) | 2 },
      },
    ]);
  });

  it("Select All, Clear All and the object snap switch map to OSMODE", async () => {
    const { engine } = await start((e) => serveCommands(e, { options: () => PROFILE }));
    const dialog = await openDialog("Tools", /Drafting Settings/, "Drafting Settings");
    await userEvent.click(within(dialog).getByRole("tab", { name: "Object Snap" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Select All" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Object snap on (F3)" }));
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([{ id: "options", params: { OSMODE: 0x3fff | 16384 } }]);
  });

  it("holds OK back while the additional angles are not numbers", async () => {
    await start((e) => serveCommands(e, { options: () => PROFILE }));
    const dialog = await openDialog("Tools", /Drafting Settings/, "Drafting Settings");
    await userEvent.click(within(dialog).getByRole("tab", { name: "Polar Tracking" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Additional angles" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Angles/ }), "15;abc");
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
  });
});

describe("Options", () => {
  it("sends the changed profile variables and the autosave interval, and keeps the preferences", async () => {
    const { engine } = await start((e) => serveCommands(e, { options: () => PROFILE, setvar: () => ({}) }));
    const dialog = await openDialog("Tools", /Options/, "Options");
    // The Display tab is first; the pickbox is on Selection.
    await userEvent.click(within(dialog).getByRole("tab", { name: "Selection" }));
    const pickbox = within(dialog).getByRole("textbox", { name: "Pickbox size (pixels)" });
    await userEvent.clear(pickbox);
    await userEvent.type(pickbox, "7");
    await userEvent.click(
      within(dialog).getByRole("checkbox", { name: "Use Shift to add to the selection" }),
    );
    await userEvent.click(within(dialog).getByRole("tab", { name: "Open and Save" }));
    const save = within(dialog).getByRole("textbox", { name: /Automatic save/ });
    await userEvent.clear(save);
    await userEvent.type(save, "5");
    await userEvent.click(within(dialog).getByRole("tab", { name: "User Preferences" }));
    await choose(within(dialog).getByRole("combobox", { name: "Theme" }), "Light");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Always the shortcut menu" }));
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      { id: "options", params: { PICKBOX: 7, PICKADD: 0 } },
      { id: "setvar", params: { name: "SAVETIME", value: 5 } },
    ]);
    expect(storedUi()?.state.theme).toBe("light");
    expect(storedUi()?.state.rightClick).toBe("menu");
  });

  // The one test of the language switch: English by default, Spanish and back through Options.
  it("opens in English, switches the language to Spanish and back", async () => {
    await start((e) => serveCommands(e, { options: () => PROFILE }));
    expect(screen.getByRole("menuitem", { name: "File" })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Command line" })).toBeTruthy();

    let dialog = await openDialog("Tools", /Options/, "Options");
    await userEvent.click(within(dialog).getByRole("tab", { name: "User Preferences" }));
    await choose(within(dialog).getByRole("combobox", { name: "Language" }), "Español");
    await ok(dialog);
    await closed();
    expect(storedUi()?.state.language).toBe("es");
    // The Spanish catalog is a lazily loaded chunk: the labels arrive after the choice.
    expect(await screen.findByRole("menuitem", { name: "Archivo" }, { timeout: 15_000 })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Línea de comandos" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "File" })).toBeNull();

    await userEvent.click(screen.getByRole("menuitem", { name: "Herramientas" }));
    await userEvent.click(await findMenuItem(/Opciones/));
    dialog = await findDialog("Opciones");
    await userEvent.click(await within(dialog).findByRole("tab", { name: "Preferencias de usuario" }));
    await choose(await within(dialog).findByRole("combobox", { name: "Idioma" }), "English");
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceptar" }));
    await closed();
    expect(storedUi()?.state.language).toBe("en");
    expect(await screen.findByRole("menuitem", { name: "File" })).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Command line" })).toBeTruthy();
  });

  it("only offers settings the engine's profile has", async () => {
    await start((e) => serveCommands(e, { options: () => PROFILE }));
    const dialog = await openDialog("Tools", /Options/, "Options");
    expect(
      within(dialog)
        .getAllByRole("tab")
        .map((t) => t.textContent),
    ).toEqual(["Display", "Open and Save", "Drafting", "Selection", "User Preferences"]);
  });
});

describe("Point Style", () => {
  it("draws the twenty styles, reads PDMODE and PDSIZE and sends ddptype", async () => {
    const { engine } = await start((e) => serveCommands(e, { ddptype: () => null }));
    const dialog = await openDialog("Format", /Point Style/, "Point Style");
    const styles = within(dialog).getByRole("radiogroup", { name: "Point styles" });
    expect(within(styles).getAllByRole("radio")).toHaveLength(20);
    expect(within(styles).getByRole("radio", { name: "Dot" }).getAttribute("aria-checked")).toBe("true");
    await userEvent.click(within(styles).getByRole("radio", { name: "Circle in a square with a cross" }));
    const size = within(dialog).getByRole("textbox", { name: "Point size in % of screen" });
    await userEvent.clear(size);
    await userEvent.type(size, "7");
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([{ id: "ddptype", params: { pdmode: 99, pdsize: -7 } }]);
  });

  it("sends an absolute size when asked for one", async () => {
    const { engine } = await start((e) => serveCommands(e, { ddptype: () => null }));
    const dialog = await openDialog("Format", /Point Style/, "Point Style");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Set size in absolute units" }));
    const size = within(dialog).getByRole("textbox", { name: "Point size in units" });
    await userEvent.clear(size);
    await userEvent.type(size, "2.5");
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([{ id: "ddptype", params: { pdmode: 0, pdsize: 2.5 } }]);
  });
});

describe("Color and Lineweight", () => {
  it("Select Color sends the color command with an index or a true color", async () => {
    const { engine } = await start((e) => serveCommands(e, { color: () => null }));
    let dialog = await openDialog("Format", /Color/, "Select Color");
    expect(within(dialog).getByRole("button", { name: "ByLayer" }).getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(within(dialog).getByRole("gridcell", { name: "Index 3, Green" }));
    await ok(dialog);
    await closed();
    dialog = await openDialog("Format", /Color/, "Select Color");
    await userEvent.click(within(dialog).getByRole("tab", { name: "True Color" }));
    const hex = within(dialog).getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "#336699");
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      { id: "color", params: { color: 3 } },
      { id: "color", params: { color: "#336699" } },
    ]);
  });

  it("Lineweight sends the lweight command in millimetres", async () => {
    const { engine } = await start((e) => serveCommands(e, { lweight: () => null }));
    const dialog = await openDialog("Format", /Lineweight/, "Lineweight");
    expect(within(dialog).getByRole("radio", { name: "ByLayer" }).getAttribute("aria-checked")).toBe("true");
    await userEvent.click(within(dialog).getByRole("radio", { name: "0.25 mm" }));
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([{ id: "lweight", params: { lineweight: 0.25 } }]);
  });
});

describe("Linetype Manager", () => {
  it("makes a linetype current, deletes one and sets the scale factors", async () => {
    const { engine } = await start((e) => {
      e.handle("query.tables", () => ({ value: tablesOf([layer("0")]) }));
      serveCommands(e, { purge: () => ({}), linetype: () => ({}), ltscale: () => ({}), setvar: () => ({}) });
    });
    const dialog = await openDialog("Format", /Linetype/, "Linetype Manager");
    const list = within(dialog).getByRole("radiogroup", { name: "Loaded linetypes" });
    expect(
      within(list)
        .getAllByRole("radio")
        .map((r) => r.getAttribute("value")),
    ).toEqual(["ByBlock", "ByLayer", "Continuous", "Dashed"]);
    // The current linetype cannot be deleted; Continuous is built in.
    await userEvent.click(within(list).getByRole("radio", { name: "Continuous" }));
    expect(within(dialog).getByRole("button", { name: "Delete" })).toHaveProperty("disabled", true);
    await userEvent.click(within(list).getByRole("radio", { name: "Dashed" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Make current" }));
    const global = within(dialog).getByRole("textbox", { name: "Global scale factor" });
    await userEvent.clear(global);
    await userEvent.type(global, "2.5");
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      { id: "linetype", params: { current: "Dashed" } },
      { id: "ltscale", params: { scale: 2.5 } },
    ]);
  });

  it("deletes an unused linetype with purge", async () => {
    let loaded = tablesOf([layer("0")]);
    const { engine } = await start((e) => {
      e.handle("query.tables", () => ({ value: loaded }));
      serveCommands(e, {
        purge: () => {
          loaded = { ...loaded, linetypes: loaded.linetypes.filter((l) => l.name !== "Dashed") };
          return {};
        },
      });
    });
    const dialog = await openDialog("Format", /Linetype/, "Linetype Manager");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Dashed" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    expect(within(dialog).queryByRole("radio", { name: "Dashed" })).toBeNull();
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([{ id: "purge", params: { type: "linetypes", names: "Dashed" } }]);
  });
});

describe("Text Style", () => {
  const STYLES = {
    current: "Standard",
    styles: [
      { name: "Standard", font: "BidCad Stroke", bigFont: "", height: 0, widthFactor: 1, oblique: 0 },
      { name: "Notes", font: "Arial", bigFont: "", height: 2.5, widthFactor: 0.8, oblique: 15 },
    ],
  };

  it("lists the styles and sends only what changed in the selected one", async () => {
    const { engine } = await start((e) =>
      serveCommands(e, { "style.list": () => STYLES, style: () => STYLES }),
    );
    const dialog = await openDialog("Format", /Text Style/, "Text Style");
    const list = within(dialog).getByRole("list", { name: "Text styles" });
    expect(
      within(list)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["StandardCurrent", "Notes"]);
    await userEvent.click(within(list).getByRole("button", { name: "Notes" }));
    expect((within(dialog).getByRole("combobox", { name: "Font" }) as HTMLInputElement).value).toBe("Arial");
    const height = within(dialog).getByRole("textbox", { name: "Text height (0 asks each time)" });
    await userEvent.clear(height);
    await userEvent.type(height, "3");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Backwards" }));
    await ok(dialog);
    await closed();
    expect(writes(engine)).toEqual([
      { id: "style", params: { name: "Notes", current: false, height: 3, backwards: true } },
    ]);
  });

  it("makes a new style from the selected one and makes it current", async () => {
    const { engine } = await start((e) =>
      serveCommands(e, { "style.list": () => STYLES, style: () => STYLES, "style.current": () => null }),
    );
    const dialog = await openDialog("Format", /Text Style/, "Text Style");
    await userEvent.click(within(dialog).getByRole("button", { name: "New" }));
    const name = within(dialog).getByRole("textbox", { name: "Style name" });
    await userEvent.clear(name);
    await userEvent.type(name, "Titles");
    await userEvent.click(within(dialog).getByRole("button", { name: "Set current" }));
    await ok(dialog);
    await closed();
    expect(writes(engine).map((w) => w.id)).toEqual(["style", "style.current"]);
    expect(writes(engine)[0]?.params).toMatchObject({
      name: "Titles",
      current: false,
      font: "BidCad Stroke",
      widthFactor: 1,
    });
    expect(writes(engine)[1]?.params).toEqual({ name: "Titles" });
  });

  it("offers the fonts the engine lists in the Font field, with where each one comes from", async () => {
    const { engine } = await start((e) =>
      serveCommands(e, {
        "style.list": () => STYLES,
        "fonts.list": () => ({
          stroke: "BidCad Stroke",
          registered: ["Sample Sans", "Sample Serif"],
          system: [],
          message: "Fonts: BidCad Stroke, 2 registered, 0 installed.",
        }),
      }),
    );
    const dialog = await openDialog("Format", /Text Style/, "Text Style");
    const font = within(dialog).getByRole("combobox", { name: "Font" }) as HTMLInputElement;
    await userEvent.click(font);
    await userEvent.keyboard("{ArrowDown}");
    const options = within(await screen.findByRole("listbox"))
      .getAllByRole("option")
      .map((o) => [
        o.querySelector(".bc-listbox-label")?.textContent,
        o.querySelector(".bc-listbox-description")?.textContent,
      ]);
    expect(options).toEqual([
      ["BidCad Stroke", "Built-in stroke font"],
      ["Sample Sans", "Registered font"],
      ["Sample Serif", "Registered font"],
      ["Arial", "Used in this drawing"],
    ]);
    expect(engine.callsOf("cmd.execute").some((c) => (c.params as { id: string }).id === "fonts.list")).toBe(
      true,
    );
    // Choosing a suggestion fills the field, and the dialog holds no native control (R-40).
    await userEvent.click(screen.getByRole("option", { name: /Sample Sans/ }));
    expect(font.value).toBe("Sample Sans");
    assertNoNativeControls(dialog);
  });

  it("still opens when the engine cannot list fonts", async () => {
    await start((e) => serveCommands(e, { "style.list": () => STYLES }));
    const dialog = await openDialog("Format", /Text Style/, "Text Style");
    const font = within(dialog).getByRole("combobox", { name: "Font" }) as HTMLInputElement;
    await userEvent.click(font);
    await userEvent.keyboard("{ArrowDown}");
    const values = within(await screen.findByRole("listbox"))
      .getAllByRole("option")
      .map((o) => o.querySelector(".bc-listbox-label")?.textContent);
    expect(values).toEqual(["BidCad Stroke", "Arial"]);
  });

  it("will not delete Standard or the current style", async () => {
    await start((e) => serveCommands(e, { "style.list": () => STYLES }));
    const dialog = await openDialog("Format", /Text Style/, "Text Style");
    expect(within(dialog).getByRole("button", { name: "Delete" })).toHaveProperty("disabled", true);
  });
});
