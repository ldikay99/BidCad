// The Page Setup Manager (PAGESETUP, File > Page Setup Manager…): the page setup of every layout, the form of
// one (OK sends one `pagesetup` command with what changed), and copying a layout's setup to another.
import type { JsonValue } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { serveCommands, writes } from "../../../../test/dialogs.ts";
import { COMMANDS, command, doc, workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, findSheet, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import { layer, tablesOf } from "../../../../test/tables.ts";

const REGISTRY = [
  ...COMMANDS,
  command("pagesetup", "Page Setup Manager...", {
    menu: ["File", "Page Setup Manager..."],
    interactive: false,
  }),
];

type Page = Record<string, JsonValue>;

const PAGE_A4: Page = {
  device: "None",
  paper: "ISO A4 (210.00 x 297.00 MM)",
  widthMm: 210,
  heightMm: 297,
  marginsMm: [5, 5, 5, 5],
  landscape: true,
  plotArea: "layout",
  scaleToFit: false,
  scale: 1,
  plotStyleTable: "",
  center: false,
  lineweights: true,
  showPlotStyles: false,
  plotTransparency: false,
  paperMm: true,
};
const PAGE_A3: Page = {
  ...PAGE_A4,
  paper: "ISO A3 (297.00 x 420.00 MM)",
  widthMm: 297,
  heightMm: 420,
  scale: 0.01,
  plotStyleTable: "monochrome.ctb",
};

const PAGE_MODEL: Page = {
  ...PAGE_A4,
  plotArea: "extents",
  scaleToFit: true,
  center: true,
};

interface Named {
  name: string;
  model: boolean;
  page: Page;
}

/** The engine's `pagesetup`, `plottermanager` and `stylesmanager` list, as far as the dialog reads them. */
function servePages(engine: FakeEngine): { pages: Record<string, Page>; named: Named[] } {
  const pages: Record<string, Page> = {
    Layout1: { ...PAGE_A4 },
    Layout2: { ...PAGE_A3 },
    Model: { ...PAGE_MODEL },
  };
  const named: Named[] = [{ name: "Check plot", model: false, page: { ...PAGE_A3, name: "Check plot" } }];
  engine.handle("query.tables", () => ({
    value: {
      ...tablesOf([layer("0")]),
      layouts: [
        { name: "Layout1", tabOrder: 1 },
        { name: "Layout2", tabOrder: 2 },
      ],
    },
  }));
  serveCommands(engine, {
    pagesetup: (params) => {
      const p = params as Record<string, JsonValue>;
      const action = p.action ?? "set";
      if (action === "list") {
        return {
          current: "Layout1",
          layouts: [
            { name: "Layout1", page: pages.Layout1 as Page },
            { name: "Layout2", page: pages.Layout2 as Page },
          ],
          model: pages.Model as Page,
          named: named as unknown as JsonValue,
          papers: ["A4", "A3"],
          plotStyleTables: ["monochrome.ctb", "default.ctb"],
          devices: ["BidCad PDF"],
          plotStyleMode: "colorDependent",
        };
      }
      if (action === "save") {
        const from = pages[String(p.layout ?? "Layout1")] as Page;
        const i = named.findIndex((n) => n.name.toLowerCase() === String(p.name).toLowerCase());
        if (i >= 0 && p.replace !== true)
          return { refuse: `page setup \`${String(p.name)}\` already exists` };
        const entry = {
          name: String(p.name),
          model: p.layout === "Model",
          page: { ...from, name: String(p.name) },
        };
        if (i >= 0) named[i] = entry;
        else named.push(entry);
        return entry as unknown as JsonValue;
      }
      if (action === "apply") {
        const n = named.find((x) => x.name === p.name);
        if (n === undefined) return { refuse: "no such page setup" };
        pages[String(p.layout)] = { ...n.page };
        return { layout: String(p.layout), page: pages[String(p.layout)] as Page };
      }
      if (action === "rename") {
        const n = named.find((x) => x.name === p.name);
        if (n === undefined) return { refuse: "no such page setup" };
        n.name = String(p.to);
        return { name: n.name, from: String(p.name) };
      }
      if (action === "delete") {
        const i = named.findIndex((x) => x.name === p.name);
        if (i < 0) return { refuse: "no such page setup" };
        named.splice(i, 1);
        return { deleted: [String(p.name)] };
      }
      if (action === "import") {
        named.push({ name: "Imported A1", model: false, page: { ...PAGE_A3, name: "Imported A1" } });
        return { imported: ["Imported A1"], skipped: [], file: String(p.fileName) };
      }
      const name = String(p.layout);
      const current = pages[name];
      if (current === undefined) return { refuse: `no layout ${name}` };
      if (p.paper === "Z9") return { refuse: "unknown paper size `Z9`" };
      const next: Page = { ...current };
      if (typeof p.paper === "string") {
        next.paper = p.paper;
        next.widthMm = p.paper === "A3" ? 297 : 210;
        next.heightMm = p.paper === "A3" ? 420 : 297;
      }
      if (typeof p.width === "number") next.widthMm = p.width;
      if (typeof p.height === "number") next.heightMm = p.height;
      for (const [from, to] of [
        ["landscape", "landscape"],
        ["scale", "scale"],
        ["scaleToFit", "scaleToFit"],
        ["center", "center"],
        ["plotStyleTable", "plotStyleTable"],
        ["lineweights", "lineweights"],
        ["displayPlotStyles", "showPlotStyles"],
        ["plotTransparency", "plotTransparency"],
        ["margins", "marginsMm"],
        ["device", "device"],
        ["upsideDown", "upsideDown"],
        ["plotArea", "plotArea"],
      ] as const) {
        const v = p[from];
        if (v !== undefined) next[to] = v;
      }
      pages[name] = next;
      return { layout: name, page: next };
    },
    plottermanager: (params) => {
      const p = params as Record<string, JsonValue>;
      if (p.action === "get") {
        return { name: p.name ?? "", papers: [{ name: "A4", width: 210, height: 297 }] };
      }
      return {
        devices: [{ name: "BidCad PDF", output: "pdf", builtin: true, papers: 12, defaultPaper: "A4" }],
      };
    },
    stylesmanager: () => ({
      tables: [
        { name: "monochrome.ctb", kind: "colorDependent" },
        { name: "default.ctb", kind: "colorDependent" },
      ],
    }),
  });
  return { pages, named };
}

beforeEach(async () => {
  resetStorage();
  await page.viewport(1440, 900);
});

async function start() {
  const engine = workbenchEngine({ commands: REGISTRY });
  engine.handle("engine.hello", () => ({
    delta: {
      prompt: { text: "Command:", active: null },
      running: null,
      docs: [doc(0, "Site plan.dxf", { layout: "Layout1" })],
      activeDoc: 0,
      selection: [],
    },
  }));
  const { pages, named } = servePages(engine);
  const view = await renderWithEngine(engine);
  return { ...view, engine, pages, named };
}

async function openManager(): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await userEvent.click(await findMenuItem(/^Page Setup Manager/));
  await findDialog("Page Setup Manager");
  // The dialog is replaced when the layouts have been read: look it up again.
  return await waitFor(
    () => {
      const found = screen.getByRole("dialog", { name: "Page Setup Manager" });
      expect(within(found).getAllByRole("option").length).toBe(4);
      return found;
    },
    { timeout: 15_000 },
  );
}

/** The rows of "Current page setup of each space": every layout, then model space. */
const spaceRows = (scope: HTMLElement) =>
  within(within(scope).getByRole("listbox", { name: "Current page setup of each space" })).getAllByRole(
    "option",
  );

const namedRows = (scope: HTMLElement) =>
  within(within(scope).getByRole("listbox", { name: "Named page setups" })).getAllByRole("option");

const pagesetups = (engine: FakeEngine) =>
  writes(engine)
    .filter((c) => c.id === "pagesetup")
    .map((c) => c.params as Record<string, JsonValue>)
    .filter((p) => p.action !== "list" && Object.keys(p).some((k) => k !== "layout"));

describe("Page Setup Manager", () => {
  it("lists every layout with its plotter, paper, orientation, scale and plot style table", async () => {
    await start();
    const dialog = await openManager();
    const [one, two, model] = spaceRows(dialog);
    expect(one?.textContent).toContain("Layout1");
    expect(one?.textContent).toContain("(current)");
    expect(one?.textContent).toContain("A4 landscape");
    expect(one?.textContent).toContain("1:1");
    expect(one?.textContent).toContain("no plot style table");
    expect(two?.textContent).toContain("A3 landscape");
    expect(two?.textContent).toContain("1:100");
    expect(two?.textContent).toContain("monochrome.ctb");
    // Model space has a page setup of its own, plotted by its extents.
    expect(model?.textContent).toContain("Model space");
    expect(model?.textContent).toContain("Extents area");
    // The named page setups of the drawing are listed too.
    expect(namedRows(dialog)[0]?.textContent).toContain("Check plot");
    assertNoNativeControls(dialog);
  });

  it("New… saves the selected layout's page setup under a name (and replaces one only when asked)", async () => {
    const { engine, named } = await start();
    const dialog = await openManager();
    await userEvent.click(within(dialog).getByRole("button", { name: "New…" }));
    const name = within(dialog).getByRole("textbox", { name: "Page setup name" });
    await userEvent.type(name, "Sheet A4");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    expect(pagesetups(engine)[0]).toEqual({
      action: "save",
      name: "Sheet A4",
      layout: "Layout1",
      replace: false,
    });
    expect(named.map((n) => n.name)).toEqual(["Check plot", "Sheet A4"]);
    await waitFor(() => expect(namedRows(dialog).length).toBe(2));
    // An existing name is replaced only through the Replace button.
    await userEvent.click(within(dialog).getByRole("button", { name: "New…" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Page setup name" }), "check plot");
    await userEvent.click(within(dialog).getByRole("button", { name: "Replace" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(2));
    expect(pagesetups(engine)[1]).toMatchObject({ action: "save", name: "check plot", replace: true });
  });

  it("keeps the selected space when its form closes, so New… saves the page setup just edited", async () => {
    await start();
    const dialog = await openManager();
    // The tab shown (Layout1) is selected at first; select the second layout, edit it and come back.
    await userEvent.click(spaceRows(dialog)[1] as HTMLElement);
    await userEvent.click(within(dialog).getByRole("button", { name: "Modify…" }));
    const form = await findDialog("Page Setup: Layout2");
    await userEvent.click(within(form).getByRole("button", { name: "Cancel" }));
    const back = await findDialog("Page Setup Manager");
    await waitFor(() => expect(spaceRows(back)[1]?.getAttribute("aria-selected")).toBe("true"));
    expect(spaceRows(back)[0]?.getAttribute("aria-selected")).toBe("false");
  });

  it("Set Current applies the named page setup to the selected layout; a model space one only to model space", async () => {
    const { engine, pages } = await start();
    const dialog = await openManager();
    await userEvent.click(spaceRows(dialog)[0] as HTMLElement);
    await userEvent.click(within(dialog).getByRole("button", { name: "Set Current" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    expect(pagesetups(engine)[0]).toEqual({ action: "apply", name: "Check plot", layout: "Layout1" });
    expect(pages.Layout1?.paper).toBe("ISO A3 (297.00 x 420.00 MM)");
    // The list shows which page setup a layout came from.
    await waitFor(() => expect(spaceRows(dialog)[0]?.textContent).toContain("Check plot"));
    // A layout page setup cannot be applied to model space.
    await userEvent.click(spaceRows(dialog)[2] as HTMLElement);
    expect(within(dialog).getByRole("button", { name: "Set Current" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByText("This page setup is for layouts.")).toBeTruthy();
  });

  it("Rename… and Delete change the named page setups, Delete after a confirmation", async () => {
    const { engine, named } = await start();
    const dialog = await openManager();
    await userEvent.click(within(dialog).getByRole("button", { name: "Rename…" }));
    const field = within(dialog).getByRole("textbox", { name: "Page setup name" });
    await userEvent.clear(field);
    await userEvent.type(field, "Final plot");
    await userEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    expect(pagesetups(engine)[0]).toEqual({ action: "rename", name: "Check plot", to: "Final plot" });
    await waitFor(() => expect(namedRows(dialog)[0]?.textContent).toContain("Final plot"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    expect(pagesetups(engine).length).toBe(1);
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete the Page Setup" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(2));
    expect(pagesetups(engine)[1]).toEqual({ action: "delete", name: "Final plot" });
    expect(named).toEqual([]);
    expect(await within(dialog).findByText(/No named page setups yet/)).toBeTruthy();
  });

  it("Import… sends a drawing file's bytes and lists what came in", async () => {
    const { engine } = await start();
    const dialog = await openManager();
    const input = within(dialog).getByLabelText("Drawing file with page setups");
    await userEvent.upload(input, new File(["0\nSECTION\n"], "Other.dxf", { type: "application/dxf" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    expect(pagesetups(engine)[0]).toEqual({
      action: "import",
      data: btoa("0\nSECTION\n"),
      fileName: "Other.dxf",
      replace: false,
    });
    expect(await within(dialog).findByText(/Imported 1 page setups from Other\.dxf/)).toBeTruthy();
    await waitFor(() => expect(namedRows(dialog).length).toBe(2));
  });

  it("Modify… on Model edits model space's page setup: its plot areas, with no layout sheet", async () => {
    const { engine } = await start();
    const dialog = await openManager();
    await userEvent.click(spaceRows(dialog)[2] as HTMLElement);
    await userEvent.click(within(dialog).getByRole("button", { name: "Modify…" }));
    const form = await findDialog("Page Setup: Model space");
    const area = within(form).getByRole("radiogroup", { name: "Plot area" });
    expect(within(area).queryByRole("radio", { name: /Layout/ })).toBeNull();
    expect(within(area).getByRole("radio", { name: "Extents" }).getAttribute("aria-checked")).toBe("true");
    // The window area needs its two corners before OK is possible.
    await userEvent.click(within(area).getByRole("radio", { name: "Window" }));
    expect(within(form).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    expect(within(form).getByRole("button", { name: "Pick Window" })).toBeTruthy();
    await userEvent.click(within(area).getByRole("radio", { name: "Limits" }));
    await userEvent.click(within(form).getByRole("checkbox", { name: "Plot upside-down" }));
    await userEvent.click(within(form).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    expect(pagesetups(engine)[0]).toEqual({ layout: "Model", upsideDown: true, plotArea: "limits" });
  });

  it("typed PAGESETUP opens it", async () => {
    const { input } = await start();
    await userEvent.type(input, "pagesetup{Enter}");
    await findDialog("Page Setup Manager");
  });

  it("Modify… sets A3 landscape at 1:100 in one pagesetup command, and the list shows it", async () => {
    const { engine } = await start();
    const dialog = await openManager();
    await userEvent.click(within(dialog).getByRole("button", { name: "Modify…" }));
    const form = await findDialog("Page Setup: Layout1");
    await userEvent.click(within(form).getByRole("combobox", { name: "Paper size" }));
    await userEvent.click(await screen.findByRole("option", { name: "A3 (297 x 420 mm)" }));
    const scale = within(form).getByRole("combobox", { name: "Scale (paper : drawing)" });
    await userEvent.clear(scale);
    await userEvent.type(scale, "1:100");
    await userEvent.click(within(form).getByRole("button", { name: "OK" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    // The drawing is in millimetres and so is the sheet: 1:100 is 0.01 paper millimetres per unit.
    expect(pagesetups(engine)[0]).toEqual({ layout: "Layout1", paper: "A3", scale: 0.01 });
    // Back to the list, which reads the setup again.
    const list = await findDialog("Page Setup Manager");
    await waitFor(() => {
      const first = spaceRows(list)[0];
      expect(first?.textContent).toContain("A3 landscape");
      expect(first?.textContent).toContain("1:100");
    });
  });

  it("the form offers the plotters, the plot style tables, margins, orientation and Fit to paper", async () => {
    const { engine } = await start();
    const dialog = await openManager();
    await userEvent.dblClick(spaceRows(dialog)[1] as HTMLElement);
    const form = await findDialog("Page Setup: Layout2");
    await userEvent.click(within(form).getByRole("radio", { name: "Portrait" }));
    await userEvent.click(within(form).getByRole("checkbox", { name: "Fit to paper" }));
    expect(within(form).getByRole("combobox", { name: "Scale (paper : drawing)" })).toHaveProperty(
      "disabled",
      true,
    );
    await userEvent.click(within(form).getByRole("checkbox", { name: "Center the plot on the paper" }));
    await userEvent.click(within(form).getByRole("checkbox", { name: "Plot transparency" }));
    const left = within(form).getByRole("textbox", { name: "Left" });
    await userEvent.clear(left);
    await userEvent.type(left, "10");
    await userEvent.click(within(form).getAllByRole("combobox", { name: "Name" })[0] as HTMLElement);
    // The first "Name" is the plotter list.
    expect((await screen.findAllByRole("option")).map((o) => o.textContent)).toEqual([
      "None (the built-in sheet)",
      "BidCad PDF (PDF)",
    ]);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(form).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    expect(pagesetups(engine)[0]).toEqual({
      layout: "Layout2",
      landscape: false,
      scaleToFit: true,
      center: true,
      plotTransparency: true,
      margins: [10, 5, 5, 5],
    });
    // Applied: nothing is left to apply.
    await waitFor(() =>
      expect(within(form).getByRole("button", { name: "Apply" })).toHaveProperty("disabled", true),
    );
  });

  it("refuses a scale that is not a ratio before sending anything, and shows the engine's refusal inline", async () => {
    const { engine } = await start();
    const dialog = await openManager();
    await userEvent.click(within(dialog).getByRole("button", { name: "Modify…" }));
    const form = await findDialog("Page Setup: Layout1");
    const scale = within(form).getByRole("combobox", { name: "Scale (paper : drawing)" });
    await userEvent.clear(scale);
    await userEvent.type(scale, "big");
    expect(within(form).getByText(/Enter a scale such as 1:100/)).toBeTruthy();
    expect(within(form).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    await userEvent.clear(scale);
    await userEvent.type(scale, "1:50");
    await userEvent.click(within(form).getByRole("combobox", { name: "Paper size" }));
    await userEvent.click(await screen.findByRole("option", { name: "Custom size…" }));
    expect(within(form).getByRole("textbox", { name: "Width (mm)" })).toBeTruthy();
    // A refusal from the engine stays in the dialog.
    engine.handle("cmd.execute", ({ id, params }) =>
      id === "pagesetup" && (params as { scale?: number }).scale !== undefined
        ? { error: { code: "badParams" as const, message: "`scale` must be positive", command: id } }
        : undefined,
    );
    await userEvent.click(within(form).getByRole("button", { name: "OK" }));
    expect((await within(form).findByRole("alert")).textContent).toContain("`scale` must be positive");
  });

  it("copies the setup of another layout in one command", async () => {
    const { engine } = await start();
    const dialog = await openManager();
    // Layout1 is selected; copy Layout2's setup onto it.
    await userEvent.click(within(dialog).getByRole("button", { name: "Copy to Layout1" }));
    await waitFor(() => expect(pagesetups(engine).length).toBe(1));
    expect(pagesetups(engine)[0]).toMatchObject({
      layout: "Layout1",
      width: 297,
      height: 420,
      landscape: true,
      scale: 0.01,
      plotStyleTable: "monochrome.ctb",
    });
    expect(await within(dialog).findByText(/Copied the page setup of Layout2 to Layout1/)).toBeTruthy();
    await waitFor(() => expect(spaceRows(dialog)[0]?.textContent).toContain("A3 landscape"));
  });

  it("fits a phone: a sheet with nothing wider than the screen, for the manager and the form", async () => {
    const { input } = await start();
    await page.viewport(360, 740);
    await userEvent.type(input, "pagesetup{Enter}");
    const sheet = await findSheet("Page Setup Manager");
    await waitFor(() => expect(within(sheet).getAllByRole("option").length).toBe(4));
    await userEvent.click(within(sheet).getByRole("button", { name: "Modify…" }));
    const form = await findSheet("Page Setup: Layout1");
    await waitFor(() => {
      const box = form.getBoundingClientRect();
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.right).toBeLessThanOrEqual(360);
      expect(box.bottom).toBeLessThanOrEqual(740);
    });
    for (const el of form.querySelectorAll<HTMLElement>("button, input, [role=combobox]")) {
      expect(el.getBoundingClientRect().right).toBeLessThanOrEqual(360);
    }
    assertNoNativeControls(form);
  });
});
