// The export options as engine commands, file names, and what the exporter refuses before it starts a
// worker (the real export worker runs in export.browser.test.ts).
import type { Snapshot, View } from "@bidcad/protocol";
import { describe, expect, it } from "vitest";
import { ExportError } from "../src/errors.ts";
import type { ExportSource } from "../src/export.ts";
import { DrawingExporter, displayWindow, exportCommand, exportFileName } from "../src/exporter.ts";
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
    expect(() => exportCommand({ format: "pdf", area: "extents" }, "Layout1")).toThrow(ExportError);
    expect(exportCommand({ format: "pdf", area: "layout" }, "Layout1").params).toEqual({ layout: "Layout1" });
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

  it("the display of model space needs the view; a layout has none to export", async () => {
    const x = new DrawingExporter(source({ currentLayout: "Layout1" }));
    await expect(x.exportDrawing({ format: "pdf", layout: "Model", area: "display" })).rejects.toMatchObject({
      code: "bad-params",
    });
  });

  it("is shut down for good by terminate", async () => {
    const x = new DrawingExporter(source());
    x.terminate();
    await expect(x.exportDrawing({ format: "pdf" })).rejects.toMatchObject({ code: "aborted" });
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
});
