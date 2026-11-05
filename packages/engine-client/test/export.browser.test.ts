// The export worker for real: a second engine instance in its own module worker of headless Chromium.
// Needs `cargo xtask wasm --dev`.
import type { DocSummary } from "@bidcad/protocol";
import { afterEach, describe, expect, it } from "vitest";
import { createEngine, type EngineClient } from "../src/client.ts";
import { ExportError } from "../src/errors.ts";
import type { ExportProgress } from "../src/export.ts";
import { printDrawing } from "../src/exporter.ts";
import { memoryJournal } from "../src/journal.ts";

const clients: EngineClient[] = [];
/** The latest document summaries each engine reported. */
const docs = new Map<EngineClient, DocSummary[]>();

function docOf(c: EngineClient, index: number): DocSummary | undefined {
  return docs.get(c)?.find((d) => d.index === index);
}

/** An engine with a new metric drawing (index 1) holding two lines, a circle and a text. */
async function engine(): Promise<EngineClient> {
  const c = createEngine({ journal: memoryJournal() });
  clients.push(c);
  c.onDelta((d) => {
    if (d.docs !== undefined) docs.set(c, d.docs);
  });
  await c.ready;
  await c.newDrawing(true);
  await c.execute("line", {
    points: [
      [0, 0],
      [100, 0],
      [100, 50],
    ],
  });
  await c.execute("circle", { center: [50, 25], radius: 10 });
  await c.execute("text", { at: [10, 10], height: 5, text: "EXPORT" });
  return c;
}

afterEach(() => {
  for (const c of clients.splice(0)) c.terminate();
  docs.clear();
});

async function bytesOf(blob: Blob): Promise<Uint8Array> {
  return new Uint8Array(await blob.arrayBuffer());
}

const startsWith = (b: Uint8Array, prefix: string) => [...prefix].every((ch, i) => b[i] === ch.charCodeAt(0));

describe("exportDrawing", () => {
  it("makes PDF, PNG, SVG and DXF in the export worker, with progress", async () => {
    const c = await engine();
    const phases: string[] = [];
    const pdf = await c.exportDrawing({ format: "pdf" }, (p: ExportProgress) => phases.push(p.phase));
    expect(pdf.mime).toBe("application/pdf");
    expect(pdf.layout).toBe("Model");
    expect(pdf.name).toMatch(/\.pdf$/);
    expect(pdf.command).toEqual({ id: "exportpdf", params: { layout: "Model", plotArea: "extents" } });
    expect(startsWith(await bytesOf(pdf.blob), "%PDF-")).toBe(true);
    expect(phases).toEqual(["snapshot", "starting", "reading", "rendering", "done"]);

    const png = await c.exportDrawing({ format: "png", dpi: 72 });
    expect(startsWith(await bytesOf(png.blob), "\x89PNG")).toBe(true);
    // The picture is not a blank sheet: it decodes, and some pixels are not paper white.
    const bitmap = await createImageBitmap(png.blob);
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const ctx = canvas.getContext("2d");
    if (ctx === null) throw new Error("no 2d context");
    ctx.drawImage(bitmap, 0, 0);
    const data = ctx.getImageData(0, 0, bitmap.width, bitmap.height).data;
    let ink = 0;
    for (let i = 0; i < data.length; i += 4) if ((data[i] ?? 255) < 200) ink += 1;
    expect(ink).toBeGreaterThan(50);

    const svg = await c.exportDrawing({ format: "svg" });
    expect((await svg.blob.text()).startsWith("<svg")).toBe(true);
    expect(svg.mime).toBe("image/svg+xml");

    const dxf = await c.exportDrawing({ format: "dxf", version: "R2010" });
    expect(await dxf.blob.text()).toContain("AC1024");
    // The DXF reopens with the same objects.
    const before = docOf(c, 1)?.entities;
    expect(before).toBe(4);
    const opened = await c.open(await dxf.blob.arrayBuffer(), "copy.dxf");
    expect(docOf(c, opened.value.index)?.entities).toBe(before);
  });

  it("leaves the drawing as it was: not saved, still editable while the export runs", async () => {
    const c = await engine();
    const exporting = c.exportDrawing({ format: "png", dpi: 300 });
    // The editing engine answers while the export worker works.
    await c.execute("line", {
      points: [
        [0, 100],
        [50, 100],
      ],
    });
    const r = await exporting;
    expect(r.blob.size).toBeGreaterThan(1000);
    expect(docOf(c, 1)?.entities).toBe(5);
    expect(docOf(c, 1)?.dirty).toBe(true);
  });

  it("cancels: the export worker is stopped and the next export starts a new one", async () => {
    const c = await engine();
    const controller = new AbortController();
    const running = c.exportDrawing(
      { format: "png", dpi: 600 },
      (p) => {
        if (p.phase === "reading") controller.abort();
      },
      controller.signal,
    );
    await expect(running).rejects.toMatchObject({ name: "ExportError", code: "aborted" });
    const again = await c.exportDrawing({ format: "pdf" });
    expect(again.blob.size).toBeGreaterThan(100);
  });

  it("reports the engine's refusal as a typed error", async () => {
    const c = await engine();
    const e = await c.exportDrawing({ format: "pdf", layout: "No Such Layout" }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ExportError);
    expect((e as ExportError).code).toBe("bad-params");
    expect((e as ExportError).info?.code).toBe("badParams");
    // The export worker is still there for the next one.
    expect((await c.exportDrawing({ format: "svg" })).mime).toBe("image/svg+xml");
  });

  it("exports a layout's sheet and the display", async () => {
    const c = await engine();
    const tables = await c.call("query.tables");
    const layout = tables.value.layouts.find((l) => l.name !== "Model")?.name;
    expect(layout).toBeDefined();
    const sheet = await c.exportDrawing({ format: "pdf", layout: layout ?? "" });
    expect(sheet.layout).toBe(layout);
    await c.call("input.resize", { width: 800, height: 600, dpr: 1 });
    const display = await c.exportDrawing({ format: "svg", area: "display" });
    expect(display.command.params).toMatchObject({ plotArea: "display" });
    expect((await display.blob.text()).startsWith("<svg")).toBe(true);
  });

  it("plots a layout's area for one export only; a layout's display without a saved view is its sheet", async () => {
    const c = await engine();
    const tables = await c.call("query.tables");
    const layout = tables.value.layouts.find((l) => l.name !== "Model")?.name ?? "";
    expect(layout).not.toBe("");
    const png = async (area?: "layout" | "display" | "extents") => {
      const r = await c.exportDrawing({
        format: "png",
        dpi: 30,
        layout,
        ...(area === undefined ? {} : { area }),
      });
      return bytesOf(r.blob);
    };
    const setup = await png();
    const sheet = await png("layout");
    // The drawing saved no view for the layout and the export worker has none of its own: the whole sheet,
    // the same file every time.
    const display = await png("display");
    expect(display).toEqual(sheet);
    expect(await png("display")).toEqual(display);
    expect(setup).toEqual(sheet);
    // A one-off area leaves the page setup alone.
    await png("extents");
    const after = await c.execute("pagesetup", { layout });
    expect((after.value as { page?: { plotArea?: string } }).page?.plotArea).toBe("layout");
  });
});

describe("printDrawing", () => {
  it("makes a print-ready PDF in the export worker and reports its paper", async () => {
    const c = await engine();
    const r = await printDrawing(c, { paper: "A3", landscape: true, plotStyleTable: "monochrome.ctb" });
    expect(r.paper).toEqual({ widthMm: 420, heightMm: 297, landscape: true, pages: 1 });
    expect(r.layout).toBe("Model");
    expect(r.name).toMatch(/\.pdf$/);
    expect(r.blob.type).toBe("application/pdf");
    const text = new TextDecoder("latin1").decode(await bytesOf(r.blob));
    expect(text.startsWith("%PDF-")).toBe(true);
    expect(text).toContain("/PrintScaling /None");
    expect(r.command).toMatchObject({
      id: "exportpdf",
      params: { print: true, plotStyleTable: "monochrome.ctb" },
    });
    // An export of the same drawing carries no paper.
    expect((await c.exportDrawing({ format: "pdf" })).paper).toBeUndefined();
    const e = await printDrawing(c, { paper: "Napkin" }).catch((x: unknown) => x);
    expect(e).toBeInstanceOf(ExportError);
  });
});
