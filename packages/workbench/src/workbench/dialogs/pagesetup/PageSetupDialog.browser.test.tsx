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

/** The engine's `pagesetup`, `plottermanager` and `stylesmanager` list, as far as the dialog reads them. */
function servePages(engine: FakeEngine): Record<string, Page> {
  const pages: Record<string, Page> = { Layout1: { ...PAGE_A4 }, Layout2: { ...PAGE_A3 } };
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
  return pages;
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
  const pages = servePages(engine);
  const view = await renderWithEngine(engine);
  return { ...view, engine, pages };
}

async function openManager(): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await userEvent.click(await findMenuItem(/^Page Setup Manager/));
  await findDialog("Page Setup Manager");
  // The dialog is replaced when the layouts have been read: look it up again.
  return await waitFor(
    () => {
      const found = screen.getByRole("dialog", { name: "Page Setup Manager" });
      expect(within(found).getAllByRole("option").length).toBe(2);
      return found;
    },
    { timeout: 15_000 },
  );
}

const pagesetups = (engine: FakeEngine) =>
  writes(engine)
    .filter((c) => c.id === "pagesetup")
    .map((c) => c.params as Record<string, JsonValue>)
    .filter((p) => Object.keys(p).some((k) => k !== "layout"));

describe("Page Setup Manager", () => {
  it("lists every layout with its plotter, paper, orientation, scale and plot style table", async () => {
    await start();
    const dialog = await openManager();
    const [one, two] = within(dialog).getAllByRole("option");
    expect(one?.textContent).toContain("Layout1");
    expect(one?.textContent).toContain("(current)");
    expect(one?.textContent).toContain("A4 landscape");
    expect(one?.textContent).toContain("1:1");
    expect(one?.textContent).toContain("no plot style table");
    expect(two?.textContent).toContain("A3 landscape");
    expect(two?.textContent).toContain("1:100");
    expect(two?.textContent).toContain("monochrome.ctb");
    assertNoNativeControls(dialog);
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
      const first = within(list).getAllByRole("option")[0];
      expect(first?.textContent).toContain("A3 landscape");
      expect(first?.textContent).toContain("1:100");
    });
  });

  it("the form offers the plotters, the plot style tables, margins, orientation and Fit to paper", async () => {
    const { engine } = await start();
    const dialog = await openManager();
    await userEvent.dblClick(within(dialog).getAllByRole("option")[1] as HTMLElement);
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
    await waitFor(() =>
      expect(within(dialog).getAllByRole("option")[0]?.textContent).toContain("A3 landscape"),
    );
  });

  it("fits a phone: a sheet with nothing wider than the screen, for the manager and the form", async () => {
    const { input } = await start();
    await page.viewport(360, 740);
    await userEvent.type(input, "pagesetup{Enter}");
    const sheet = await findSheet("Page Setup Manager");
    await waitFor(() => expect(within(sheet).getAllByRole("option").length).toBe(2));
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
