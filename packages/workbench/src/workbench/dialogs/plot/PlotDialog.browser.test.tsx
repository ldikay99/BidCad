// The Plot dialog (PLOT, File > Print…, Plot Preview): the sheet or part of model space as PDF, PNG or SVG,
// made in the export worker; a live preview that follows the settings, a full-size preview, "Apply to layout".
import { ExportError, type JsonValue } from "@bidcad/engine-client";
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { assertNoNativeControls } from "@bidcad/ui-kit/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { serveCommands, writes } from "../../../../test/dialogs.ts";
import { COMMANDS, command, doc, workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, findMenuItem, findSheet, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import { layer, tablesOf } from "../../../../test/tables.ts";

const REGISTRY = [
  ...COMMANDS,
  command("plot", "Print...", {
    menu: ["File", "Print..."],
    shortcut: "Cmd+P",
    aliases: ["print"],
    interactive: false,
  }),
  command("preview", "Plot Preview", {
    menu: ["File", "Plot Preview"],
    aliases: ["pre"],
    interactive: false,
  }),
  command("pagesetup", "Page Setup Manager...", {
    menu: ["File", "Page Setup Manager..."],
    interactive: false,
  }),
];

const SHEET_PAGE: Record<string, JsonValue> = {
  device: "None",
  paper: "ISO A4 (210.00 x 297.00 MM)",
  widthMm: 210,
  heightMm: 297,
  marginsMm: [5, 5, 5, 5],
  landscape: true,
  plotArea: "layout",
  scaleToFit: false,
  scale: 1,
  plotStyleTable: "monochrome.ctb",
  center: false,
  lineweights: true,
  showPlotStyles: false,
  plotTransparency: false,
  paperMm: true,
};

beforeEach(async () => {
  resetStorage();
  vi.restoreAllMocks();
  await page.viewport(1440, 900);
});

function captureDownloads(): Array<{ name: string }> {
  const downloads: Array<{ name: string }> = [];
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    downloads.push({ name: this.download });
  });
  return downloads;
}

async function start(layout: string | null = null) {
  const engine = workbenchEngine({ commands: REGISTRY });
  engine.handle("engine.hello", () => ({
    delta: {
      prompt: { text: "Command:", active: null },
      running: null,
      docs: [doc(0, "Site plan.dxf", layout === null ? {} : { layout })],
      activeDoc: 0,
      selection: [],
    },
  }));
  engine.handle("query.tables", () => ({
    value: { ...tablesOf([layer("0")]), layouts: [{ name: "Sheet A1", tabOrder: 1 }] },
  }));
  serveCommands(engine, {
    pagesetup: (params) => {
      const p = params as Record<string, JsonValue>;
      if (p.action === "list") {
        return {
          current: layout ?? "Model",
          layouts: [{ name: "Sheet A1", page: SHEET_PAGE }],
          model: { ...SHEET_PAGE, plotArea: "extents" },
          named: [],
          plotStyleTables: ["monochrome.ctb"],
        };
      }
      return {
        layout: String(p.layout),
        page: { ...SHEET_PAGE, ...(p.paper === undefined ? {} : { paper: p.paper }) },
      };
    },
    plottermanager: (params) => {
      const p = params as Record<string, JsonValue>;
      return p.action === "get"
        ? { name: String(p.name), output: "pdf", papers: [] }
        : { devices: [{ name: "BidCad PDF", output: "pdf" }] };
    },
    stylesmanager: () => ({
      tables: [
        { name: "monochrome.ctb", kind: "colorDependent" },
        { name: "grayscale.ctb", kind: "colorDependent" },
      ],
    }),
  });
  const view = await renderWithEngine(engine);
  return { ...view, engine };
}

async function openPlot(item: RegExp = /^Print\.\.\./): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
  await userEvent.click(await findMenuItem(item));
  return await findDialog("Plot");
}

const historyText = () => screen.getByRole("log", { name: "Command history" }).textContent ?? "";
const pagesetups = (engine: FakeEngine) =>
  writes(engine)
    .filter((c) => c.id === "pagesetup")
    .map((c) => c.params as Record<string, JsonValue>);

describe("Plot dialog", () => {
  it("Print… plots model space to a PDF under the drawing's name, from the export worker", async () => {
    const { engine } = await start();
    const downloads = captureDownloads();
    const dialog = await openPlot();
    expect(within(dialog).getByRole("combobox", { name: "Printer or plotter" }).textContent).toContain("PDF");
    expect((within(dialog).getByRole("textbox", { name: "File name" }) as HTMLInputElement).value).toBe(
      "Site plan.pdf",
    );
    // No copies field: a browser tab has no print path of its own.
    expect(within(dialog).queryByText(/copies/i)).toBeNull();
    assertNoNativeControls(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Plot" })).toBeNull());
    const made = engine.exports.filter((o) => o.format === "pdf");
    expect(made).toEqual([
      { format: "pdf", name: "Site plan.pdf", layout: "Model", area: "extents", scale: "fit" },
    ]);
    expect(downloads.map((d) => d.name)).toEqual(["Site plan.pdf"]);
    expect(historyText()).toContain("Exported Site plan.pdf");
  });

  it("a preview thumbnail follows the settings and is made again after a pause", async () => {
    const { engine } = await start();
    const dialog = await openPlot();
    const img = (await within(dialog).findByRole("img", { name: "Plot preview" })).getAttribute("src");
    expect(img?.startsWith("blob:")).toBe(true);
    const previews = () => engine.exports.filter((o) => o.format === "png" && o.dpi === 72);
    expect(previews().length).toBe(1);
    expect(previews()[0]).toMatchObject({ layout: "Model", area: "extents", scale: "fit" });
    // A different scale: a second picture, in the drawing's units (millimetres: 1:100 is 0.01).
    const scale = within(dialog).getByRole("combobox", { name: "Scale (paper : drawing)" });
    await userEvent.clear(scale);
    await userEvent.type(scale, "1:100");
    await waitFor(() => expect(previews().length).toBe(2), { timeout: 5000 });
    expect(previews()[1]?.scale).toBeCloseTo(0.01);
  });

  it("settings changed in quick succession make one new picture, and a picture in flight is cancelled", async () => {
    const { engine } = await start();
    const signals: AbortSignal[] = [];
    engine.handleExport((_options, _progress, signal) => {
      if (signal !== undefined) signals.push(signal);
      return new Promise((resolve) => {
        signal?.addEventListener("abort", () =>
          resolve(new ExportError("aborted", "The export was cancelled.")),
        );
      });
    });
    const dialog = await openPlot();
    await waitFor(() => expect(signals.length).toBe(1), { timeout: 5000 });
    // Changing a setting while the first picture is being made cancels it.
    await userEvent.click(within(dialog).getByRole("radio", { name: "Display" }));
    expect(signals[0]?.aborted).toBe(true);
    await waitFor(() => expect(signals.length).toBe(2), { timeout: 5000 });
    expect(within(dialog).getByText("Preparing the preview…")).toBeTruthy();
  });

  it("Preview… shows the sheet at full size, and Close returns to the settings", async () => {
    const { engine } = await start();
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("button", { name: "Preview…" }));
    const sheet = await findDialog("Plot Preview");
    const img = (await within(sheet).findByRole("img", {
      name: "Plot preview, full size",
    })) as HTMLImageElement;
    expect(img.src.startsWith("blob:")).toBe(true);
    expect(engine.exports.some((o) => o.format === "png" && o.dpi === 150)).toBe(true);
    await userEvent.click(within(sheet).getByRole("button", { name: "Close" }));
    await findDialog("Plot");
  });

  it("Plot Preview (PREVIEW) opens straight on the full-size sheet", async () => {
    await start();
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.click(await findMenuItem(/^Plot Preview/));
    const sheet = await findDialog("Plot Preview");
    expect(await within(sheet).findByRole("img", { name: "Plot preview, full size" })).toBeTruthy();
  });

  it("a layout plots its sheet with its page setup; Apply to layout keeps the paper in the layout first", async () => {
    const { engine } = await start("Sheet A1");
    captureDownloads();
    const dialog = await openPlot();
    expect(within(dialog).getByRole("combobox", { name: "Space" }).textContent).toContain("Sheet A1");
    await waitFor(() =>
      expect(within(dialog).getByText(/Page setup: No plotter · A4 landscape/)).toBeTruthy(),
    );
    expect(within(dialog).queryByRole("combobox", { name: "Scale (paper : drawing)" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Paper size" }));
    await userEvent.click(await screen.findByRole("option", { name: "A3 (297 x 420 mm)" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Apply to layout" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    await waitFor(() => expect(engine.exports.some((o) => o.format === "pdf")).toBe(true));
    expect(pagesetups(engine).filter((p) => p.paper !== undefined)).toEqual([
      { layout: "Sheet A1", paper: "A3" },
    ]);
    expect(engine.exports.find((o) => o.format === "pdf")).toEqual({
      format: "pdf",
      name: "Site plan.pdf",
      layout: "Sheet A1",
      area: "layout",
      paper: "A3",
    });
  });

  it("without Apply to layout the page setup is left alone", async () => {
    const { engine } = await start("Sheet A1");
    captureDownloads();
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Paper size" }));
    await userEvent.click(await screen.findByRole("option", { name: "A3 (297 x 420 mm)" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    await waitFor(() => expect(engine.exports.some((o) => o.format === "pdf")).toBe(true));
    expect(pagesetups(engine).filter((p) => p.paper !== undefined)).toEqual([]);
  });

  it("Print… makes a print-ready PDF and hands it to a tab where the browser cannot print a PDF in a frame", async () => {
    const { engine } = await start();
    // The fake engine answers like the export worker: a print-ready PDF comes back with its paper.
    const exportDrawing = engine.exportDrawing.bind(engine);
    engine.exportDrawing = async (options, onProgress, signal) => ({
      ...(await exportDrawing(options, onProgress, signal)),
      paper: { widthMm: 297, heightMm: 210, landscape: true, pages: 1 },
    });
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(false);
    const tab = { location: { href: "" }, close: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("button", { name: "Print…" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Plot" })).toBeNull());
    // The tab was opened in the click, and the PDF went to it.
    expect(open).toHaveBeenCalledTimes(1);
    expect(tab.location.href.startsWith("blob:")).toBe(true);
    const printed = engine.exports.filter((o) => o.print === true);
    expect(printed).toEqual([
      { format: "pdf", name: "Site plan.pdf", layout: "Model", area: "extents", scale: "fit", print: true },
    ]);
    expect(historyText()).toContain("Opened Site plan.pdf in a new tab");
  });

  it("Print… shows its progress and closes the tab it opened when the print fails", async () => {
    const { engine } = await start();
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(false);
    const tab = { location: { href: "" }, close: vi.fn() };
    vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    engine.handleExport((options) =>
      options.print === true ? new ExportError("failed", "no paper") : undefined,
    );
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("button", { name: "Print…" }));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("no paper");
    expect(tab.close).toHaveBeenCalled();
    expect(historyText()).toContain("Site plan.pdf could not be printed: no paper");
  });

  it("a layout plot area other than the page setup's is kept in the layout when plotting, and a window needs its corners", async () => {
    const { engine } = await start("Sheet A1");
    captureDownloads();
    const dialog = await openPlot();
    const area = within(dialog).getByRole("radiogroup", { name: "Plot area" });
    expect(
      within(area).getByRole("radio", { name: "As in the page setup" }).getAttribute("aria-checked"),
    ).toBe("true");
    await userEvent.click(within(area).getByRole("radio", { name: "Window" }));
    expect(within(dialog).getByRole("button", { name: "Plot" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByRole("button", { name: "Print…" })).toHaveProperty("disabled", true);
    await userEvent.click(within(area).getByRole("radio", { name: "Extents" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    await waitFor(() => expect(engine.exports.some((o) => o.format === "pdf")).toBe(true));
    expect(pagesetups(engine).filter((p) => p.plotArea !== undefined)).toEqual([
      { layout: "Sheet A1", plotArea: "extents" },
    ]);
  });

  it("upside-down, a plot style table, transparency and an offset reach the plot", async () => {
    const { engine } = await start();
    captureDownloads();
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Upside-down" }));
    await userEvent.click(await screen.findByRole("option", { name: "Plot upside-down" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Plot style table" }));
    await userEvent.click(await screen.findByRole("option", { name: "monochrome.ctb" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Transparency" }));
    await userEvent.click(await screen.findByRole("option", { name: "Plot transparency" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Center the plot on the paper" }));
    const x = within(dialog).getByRole("textbox", { name: "X offset (mm)" });
    await userEvent.clear(x);
    await userEvent.type(x, "12.5");
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    await waitFor(() => expect(engine.exports.some((o) => o.format === "pdf")).toBe(true));
    expect(engine.exports.find((o) => o.format === "pdf")).toMatchObject({
      layout: "Model",
      upsideDown: true,
      plotStyleTable: "monochrome.ctb",
      plotTransparency: true,
      center: false,
      offset: [12.5, 0],
    });
  });

  it("an offset that is not a number refuses the plot", async () => {
    await start();
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Center the plot on the paper" }));
    const x = within(dialog).getByRole("textbox", { name: "X offset (mm)" });
    await userEvent.clear(x);
    await userEvent.type(x, "far");
    expect(within(dialog).getByText(/Offsets are numbers of millimeters/)).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Plot" })).toHaveProperty("disabled", true);
  });

  it("a layout on a plotter that makes SVG plots SVG, and has no picture preview", async () => {
    const { engine } = await start("Sheet A1");
    engine.handle("cmd.execute", ({ id, params }) => {
      if (id === "pagesetup") {
        return {
          value: {
            layout: String((params as { layout?: string }).layout),
            page: { ...SHEET_PAGE, device: "BidCad SVG" },
          },
        };
      }
      if (id === "plottermanager") return { value: { name: "BidCad SVG", output: "svg", papers: [] } };
      return undefined;
    });
    const dialog = await openPlot();
    const format = within(dialog).getByRole("combobox", { name: "Printer or plotter" });
    await waitFor(() => expect(format.textContent).toContain("SVG"));
    expect(format).toHaveProperty("disabled", true);
    expect(within(dialog).getByText(/This layout prints on BidCad SVG/)).toBeTruthy();
    expect((within(dialog).getByRole("textbox", { name: "File name" }) as HTMLInputElement).value).toBe(
      "Site plan.svg",
    );
    expect(within(dialog).getByText(/No preview: this layout's plotter does not make pictures/)).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Preview…" })).toHaveProperty("disabled", true);
    expect(engine.exports).toEqual([]);
  });

  it("Page Setup… opens the Page Setup form of the layout", async () => {
    await start("Sheet A1");
    const dialog = await openPlot();
    await userEvent.click(await within(dialog).findByRole("button", { name: "Page Setup…" }));
    await findDialog("Page Setup: Sheet A1");
  });

  it("refuses a scale that is not a ratio and a window plot without its window", async () => {
    await start();
    const dialog = await openPlot();
    const scale = within(dialog).getByRole("combobox", { name: "Scale (paper : drawing)" });
    await userEvent.clear(scale);
    await userEvent.type(scale, "big");
    expect(within(dialog).getByText(/Enter a scale such as 1:100/)).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Plot" })).toHaveProperty("disabled", true);
    await userEvent.clear(scale);
    await userEvent.type(scale, "1:20");
    expect(within(dialog).getByRole("button", { name: "Plot" })).toHaveProperty("disabled", false);
    await userEvent.click(within(dialog).getByRole("radio", { name: "Window" }));
    expect(within(dialog).getByRole("button", { name: "Plot" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByRole("button", { name: "Pick Window" })).toBeTruthy();
  });

  it("shows the progress with Cancel while the file is made, and Cancel stops it", async () => {
    const { engine } = await start();
    captureDownloads();
    engine.handleExport((options, progress, signal) => {
      if (options.format !== "pdf") return "png";
      return new Promise((resolve) => {
        progress({ phase: "rendering", fraction: 0.4 });
        signal?.addEventListener("abort", () =>
          resolve(new ExportError("aborted", "The export was cancelled.")),
        );
      });
    });
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    const bar = await within(dialog).findByRole("progressbar", { name: "Export progress" });
    await waitFor(() => expect(bar.getAttribute("aria-valuenow")).toBe("40"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel Export" }));
    await waitFor(() => expect(historyText()).toContain("The export of Site plan.pdf was cancelled."));
  });

  it("shows why plotting failed", async () => {
    const { engine } = await start();
    engine.handleExport((options) =>
      options.format === "pdf" ? new ExportError("bad-params", "unknown paper `Z9`") : "png",
    );
    const dialog = await openPlot();
    await userEvent.click(within(dialog).getByRole("button", { name: "Plot" }));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("unknown paper");
  });

  it("PLOT and PREVIEW typed at Command: open it; the PNG choice takes a resolution", async () => {
    const { input } = await start();
    await userEvent.type(input, "plot{Enter}");
    const dialog = await findDialog("Plot");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Printer or plotter" }));
    expect((await screen.findAllByRole("option")).map((o) => o.textContent)).toEqual([
      "PDF document",
      "PNG image",
      "SVG drawing",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "PNG image" }));
    expect(within(dialog).getByRole("combobox", { name: "Resolution" })).toBeTruthy();
    expect((within(dialog).getByRole("textbox", { name: "File name" }) as HTMLInputElement).value).toBe(
      "Site plan.png",
    );
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await userEvent.type(input, "preview{Enter}");
    await findDialog("Plot Preview");
  });

  it("Ctrl+P opens it", async () => {
    const { input } = await start();
    input.focus();
    await userEvent.keyboard("{Control>}p{/Control}");
    await findDialog("Plot");
  });

  it("fits a phone: a sheet with nothing wider than the screen", async () => {
    const { input } = await start();
    await page.viewport(360, 740);
    await userEvent.type(input, "plot{Enter}");
    const sheet = await findSheet("Plot");
    await waitFor(() => {
      const box = sheet.getBoundingClientRect();
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.right).toBeLessThanOrEqual(360);
      expect(box.bottom).toBeLessThanOrEqual(740);
    });
    for (const el of sheet.querySelectorAll<HTMLElement>("button, input, [role=combobox]")) {
      expect(el.getBoundingClientRect().right).toBeLessThanOrEqual(360);
    }
    expect(within(sheet).getByRole("button", { name: "Plot" })).toBeTruthy();
    assertNoNativeControls(sheet);
  });

  it("fits a tablet and a laptop: two columns, nothing outside the screen", async () => {
    const { input } = await start();
    for (const [w, h] of [
      [768, 1024],
      [1440, 900],
    ] as const) {
      await page.viewport(w, h);
      await userEvent.type(input, "plot{Enter}");
      const dialog = await findDialog("Plot");
      await waitFor(() => {
        const box = dialog.getBoundingClientRect();
        expect(box.left).toBeGreaterThanOrEqual(0);
        expect(box.right).toBeLessThanOrEqual(w);
        expect(box.top).toBeGreaterThanOrEqual(0);
        expect(box.bottom).toBeLessThanOrEqual(h);
      });
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    }
  });
});
