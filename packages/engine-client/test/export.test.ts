// The export options as engine commands, file names, and what the exporter refuses before it starts a
// worker (the real export worker runs in export.browser.test.ts).
import type { Snapshot, View } from "@bidcad/protocol";
import { describe, expect, it, vi } from "vitest";
import { ExportError } from "../src/errors.ts";
import type { ExportOptions, ExportResult, ExportSource } from "../src/export.ts";
import {
  DrawingExporter,
  displayWindow,
  exportCommand,
  exportFileName,
  printDrawing,
  workerParams,
} from "../src/exporter.ts";
import { createFakeEngine } from "../src/testing.ts";

describe("exportCommand", () => {
  it("PDF is exportpdf with the plot parameters", () => {
    expect(exportCommand({ format: "pdf" }, "Model")).toEqual({
      id: "exportpdf",
      params: { layout: "Model", plotArea: "extents" },
    });
    expect(
      exportCommand(
        { format: "pdf", paper: "A3", landscape: true, scale: "1:50", lineweights: false },
        "Model",
      ),
    ).toEqual({
      id: "exportpdf",
      params: {
        layout: "Model",
        plotArea: "extents",
        paper: "A3",
        landscape: true,
        fit: false,
        scale: "1:50",
        lineweights: false,
      },
    });
  });

  it("images are plot with an output and PNG takes its resolution", () => {
    expect(exportCommand({ format: "png", dpi: 150, scale: "fit" }, "Model")).toEqual({
      id: "plot",
      params: { layout: "Model", output: "png", plotArea: "extents", fit: true, resolution: 150 },
    });
    expect(exportCommand({ format: "svg", dpi: 150 }, "Layout1")).toEqual({
      id: "plot",
      params: { layout: "Layout1", output: "svg" },
    });
  });

  it("areas: a window needs its corners, layouts export their sheet", () => {
    expect(
      exportCommand(
        {
          format: "pdf",
          area: "window",
          window: [
            [0, 0],
            [10, 5],
          ],
        },
        "model",
      ).params,
    ).toMatchObject({
      plotArea: "window",
      window: [
        [0, 0],
        [10, 5],
      ],
    });
    expect(exportCommand({ format: "pdf", area: "display" }, "Model").params.plotArea).toBe("display");
    expect(() => exportCommand({ format: "pdf", area: "window" }, "Model")).toThrow(ExportError);
    expect(() => exportCommand({ format: "pdf", area: "layout" }, "Model")).toThrow(ExportError);
  });

  it("a layout plots its page setup's area, or an area given for this export only", () => {
    // No area: the page setup's own (the command names none).
    expect(exportCommand({ format: "pdf" }, "Layout1").params).toEqual({ layout: "Layout1" });
    // One-off areas: the whole sheet, its extents, limits, display or a window of the sheet.
    for (const area of ["layout", "extents", "limits", "display"] as const) {
      expect(exportCommand({ format: "pdf", area }, "Layout1").params).toEqual({
        layout: "Layout1",
        plotArea: area,
      });
    }
    expect(
      exportCommand(
        {
          format: "png",
          area: "window",
          window: [
            [10, 20],
            [200, 150],
          ],
        },
        "Layout1",
      ).params,
    ).toEqual({
      layout: "Layout1",
      output: "png",
      plotArea: "window",
      window: [
        [10, 20],
        [200, 150],
      ],
    });
    expect(() => exportCommand({ format: "pdf", area: "window" }, "Layout1")).toThrow(ExportError);
    // Centring and offsets stay model space's.
    expect(
      exportCommand({ format: "pdf", area: "extents", center: false, offset: [1, 2] }, "Layout1").params,
    ).toEqual({
      layout: "Layout1",
      plotArea: "extents",
    });
  });

  it("DXF is EXPORT with the version and binary", () => {
    expect(exportCommand({ format: "dxf" }, "Model")).toEqual({ id: "export", params: { format: "dxf" } });
    expect(exportCommand({ format: "dxf", version: "R2007", binary: true }, "Model")).toEqual({
      id: "export",
      params: { format: "dxf", version: "R2007", binary: true },
    });
  });
});

describe("exportFileName", () => {
  it("keeps the stem and swaps the extension", () => {
    expect(exportFileName("Plan.dxf", "pdf")).toBe("Plan.pdf");
    expect(exportFileName("House plan.DWG", "png")).toBe("House plan.png");
    expect(exportFileName("Drawing1", "svg")).toBe("Drawing1.svg");
    expect(exportFileName("Plan.pdf", "dxf")).toBe("Plan.dxf");
    expect(exportFileName("  ", "dxf")).toBe("Drawing.dxf");
    expect(exportFileName("v1.2 site", "pdf")).toBe("v1.2 site.pdf");
  });
});

describe("displayWindow", () => {
  it("is the view's rectangle with the canvas's aspect", () => {
    const view: View = {
      center: { x: 10, y: 20 },
      height: 10,
      viewportWidth: 200,
      viewportHeight: 100,
      dpr: 1,
      pixelSize: 0.1,
    };
    expect(displayWindow(view)).toEqual([
      [0, 15],
      [20, 25],
    ]);
    expect(displayWindow({ ...view, viewportWidth: 0 })).toEqual([
      [5, 15],
      [15, 25],
    ]);
  });
});

function source(overrides: Partial<ExportSource> = {}): ExportSource & { snapshots: number } {
  const s = {
    snapshots: 0,
    snapshot(): Promise<{ value: Snapshot; bytes?: ArrayBuffer }> {
      s.snapshots += 1;
      return Promise.resolve({ value: { active: null, docs: [] } });
    },
    view: () => Promise.reject(new Error("no view")),
    currentLayout: null as string | null | undefined,
    currentTitle: "Plan",
    fonts: () => [],
    ...overrides,
  };
  return s;
}

describe("DrawingExporter before the worker", () => {
  it("refuses unknown formats, a missing drawing and a cancelled signal", async () => {
    const src = source();
    const x = new DrawingExporter(src);
    await expect(x.exportDrawing({ format: "dwf" as "pdf" })).rejects.toMatchObject({ code: "bad-params" });
    const none = new DrawingExporter(source({ currentLayout: undefined }));
    await expect(none.exportDrawing({ format: "pdf" })).rejects.toMatchObject({ code: "no-drawing" });
    const aborted = new AbortController();
    aborted.abort();
    await expect(x.exportDrawing({ format: "pdf" }, undefined, aborted.signal)).rejects.toMatchObject({
      code: "aborted",
    });
    // A snapshot without the active drawing: nothing to export.
    await expect(x.exportDrawing({ format: "pdf" })).rejects.toMatchObject({ code: "no-drawing" });
    expect(src.snapshots).toBe(1);
    expect(x.active).toBe(false);
  });

  it("the display of model space needs the view", async () => {
    const x = new DrawingExporter(source({ currentLayout: "Layout1" }));
    await expect(x.exportDrawing({ format: "pdf", layout: "Model", area: "display" })).rejects.toMatchObject({
      code: "bad-params",
    });
  });

  it("a layout's display asks for no view: the export worker plots the layout's saved view", async () => {
    const view = vi.fn(() => Promise.reject(new Error("no view")));
    // Model space is shown and a layout's display is exported: its view is not the model view.
    const src = source({ currentLayout: null, view });
    const x = new DrawingExporter(src);
    await expect(
      x.exportDrawing({ format: "pdf", layout: "Layout1", area: "display" }),
    ).rejects.toMatchObject({
      code: "no-drawing",
    });
    expect(view).not.toHaveBeenCalled();
    expect(src.snapshots).toBe(1);
  });
});

describe("workerParams", () => {
  const view: View = {
    center: { x: 10, y: 20 },
    height: 10,
    viewportWidth: 200,
    viewportHeight: 100,
    dpr: 1,
    pixelSize: 0.1,
  };

  it("model space's display becomes the window on screen", () => {
    const command = exportCommand({ format: "pdf", area: "display" }, "Model");
    expect(workerParams(command, view)).toEqual({
      layout: "Model",
      plotArea: "window",
      window: [
        [0, 15],
        [20, 25],
      ],
    });
    expect(command.params.plotArea).toBe("display");
    expect(() => workerParams(command, null)).toThrow(ExportError);
  });

  it("a layout's display stays the display, with or without a view", () => {
    const command = exportCommand({ format: "svg", area: "display" }, "Layout1");
    const expected = { layout: "Layout1", output: "svg", plotArea: "display" };
    expect(workerParams(command, null)).toEqual(expected);
    expect(workerParams(command, view)).toEqual(expected);
  });

  it("is shut down for good by terminate", async () => {
    const x = new DrawingExporter(source());
    x.terminate();
    await expect(x.exportDrawing({ format: "pdf" })).rejects.toMatchObject({ code: "aborted" });
  });
});

describe("plot styles, placement and printing as engine parameters", () => {
  it("passes the plot style table, transparency, centring and offsets", () => {
    expect(
      exportCommand(
        {
          format: "pdf",
          plotStyleTable: "monochrome.ctb",
          plotTransparency: true,
          center: false,
          offset: [10, 20],
        },
        "Model",
      ).params,
    ).toEqual({
      layout: "Model",
      plotArea: "extents",
      plotStyleTable: "monochrome.ctb",
      plotTransparency: true,
      center: false,
      offset: [10, 20],
    });
    // A layout's sheet has no centring or offset of its own; an empty table name is left out.
    expect(
      exportCommand({ format: "svg", center: true, offset: [1, 2], plotStyleTable: "" }, "Layout1").params,
    ).toEqual({ layout: "Layout1", output: "svg" });
  });

  it("passes upside-down and a plotter for PDF", () => {
    expect(
      exportCommand({ format: "pdf", upsideDown: true, device: "Office PDF" }, "Layout1").params,
    ).toEqual({
      layout: "Layout1",
      upsideDown: true,
      device: "Office PDF",
    });
    expect(exportCommand({ format: "pdf", device: "" }, "Layout1").params).toEqual({ layout: "Layout1" });
    expect(() => exportCommand({ format: "png", device: "Office PDF" }, "Model")).toThrow(ExportError);
  });

  it("print is a PDF with print: true; other formats are refused", () => {
    expect(exportCommand({ format: "pdf", print: true, paper: "A4" }, "Layout1")).toEqual({
      id: "exportpdf",
      params: { layout: "Layout1", paper: "A4", print: true },
    });
    expect(() => exportCommand({ format: "png", print: true }, "Model")).toThrow(ExportError);
  });
});

describe("printDrawing", () => {
  const paper = { widthMm: 297, heightMm: 210, landscape: true, pages: 1 };

  function printer(withPaper: boolean) {
    const calls: ExportOptions[] = [];
    return {
      calls,
      exportDrawing: (options: ExportOptions) => {
        calls.push(options);
        const r: ExportResult = {
          blob: new Blob(["%PDF-"], { type: "application/pdf" }),
          name: "Plan.pdf",
          mime: "application/pdf",
          layout: "Model",
          command: exportCommand(options, "Model"),
        };
        if (withPaper) r.paper = paper;
        return Promise.resolve(r);
      },
    };
  }

  it("asks for a print-ready PDF and returns it with its paper", async () => {
    const p = printer(true);
    const r = await printDrawing(p, { paper: "A4", landscape: true, plotStyleTable: "grayscale.ctb" });
    expect(p.calls).toEqual([
      { paper: "A4", landscape: true, plotStyleTable: "grayscale.ctb", format: "pdf", print: true },
    ]);
    expect(r.paper).toEqual(paper);
    expect(r.name).toBe("Plan.pdf");
    expect(r.layout).toBe("Model");
    expect(r.command).toEqual({
      id: "exportpdf",
      params: {
        layout: "Model",
        plotArea: "extents",
        paper: "A4",
        landscape: true,
        plotStyleTable: "grayscale.ctb",
        print: true,
      },
    });
    expect(await r.blob.text()).toBe("%PDF-");
  });

  it("fails when the file comes back without its paper", async () => {
    await expect(printDrawing(printer(false))).rejects.toMatchObject({ code: "failed" });
  });
});

describe("the fake engine's exports", () => {
  it("records the options and answers with a typed file", async () => {
    const fake = createFakeEngine();
    const progress: string[] = [];
    const r = await fake.exportDrawing({ format: "png", dpi: 72 }, (p) => progress.push(p.phase));
    expect(r.mime).toBe("image/png");
    expect(r.name).toBe("Drawing.png");
    expect(r.command.id).toBe("plot");
    expect(await r.blob.text()).toBe("fake png");
    expect(progress).toEqual(["rendering"]);
    expect(fake.exports).toEqual([{ format: "png", dpi: 72 }]);
    fake.handleExport(() => new ExportError("too-large", "too big"));
    await expect(fake.exportDrawing({ format: "pdf" })).rejects.toMatchObject({ code: "too-large" });
  });

  it("answers a print job with its paper, as the export worker does", async () => {
    const fake = createFakeEngine();
    expect((await fake.exportDrawing({ format: "pdf" })).paper).toBeUndefined();
    const printed = await printDrawing(fake, { paper: "ISO A3 (297.00 x 420.00 MM)", landscape: false });
    expect(printed.paper).toEqual({ widthMm: 297, heightMm: 420, landscape: false, pages: 1 });
    expect(printed.command.params).toMatchObject({ print: true });
    expect((await printDrawing(fake)).paper).toEqual({
      widthMm: 297,
      heightMm: 210,
      landscape: true,
      pages: 1,
    });
    expect((await printDrawing(fake, { paper: "Letter" })).paper).toMatchObject({
      widthMm: 279.4,
      heightMm: 215.9,
    });
  });
});
