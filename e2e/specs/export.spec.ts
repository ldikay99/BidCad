// Exporting in the browser (P6.1, QA1-003): File > Export… and EXPORT / PLOT / PREVIEW typed at the command
// line open the Export dialog; the file (PDF, PNG, SVG, DXF) is made in the export worker and downloaded.
// The three sample drawings export in every format; a large drawing stays editable while it exports; Cancel
// stops an export.
import { readFile } from "node:fs/promises";
import { loadavg } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { type Download, expect, type Locator, type Page, test } from "@playwright/test";
import { generateDxf } from "../../perf/gen-dxf.ts";
import { historyText } from "../support/qa1.ts";
import { canvasHost, entities, openWorkbench, typeCommand } from "../support/workbench.ts";

const SAMPLES_DIR = join(dirname(fileURLToPath(import.meta.url)), "../../apps/web/public/samples");
const SAMPLES = ["mechanical-assembly.dxf", "residential-building.dxf", "subdivision-site-plan.dxf"];

type Format = "pdf" | "png" | "svg" | "dxf";
const FORMAT_LABEL: Record<Format, string> = {
  pdf: "PDF document",
  png: "PNG image",
  svg: "SVG drawing",
  dxf: "DXF drawing",
};

/** Exports of large drawings on a loaded machine (development engine) take a while. */
const EXPORT_TIMEOUT_MS = 120_000;

async function openFile(page: Page, name: string, buffer: Buffer): Promise<void> {
  await page.getByTestId("file-input").setInputFiles({ name, mimeType: "application/dxf", buffer });
  await expect(page.getByRole("tab", { name }).first()).toBeVisible({ timeout: 60_000 });
}

/** File > Export…, or EXPORT typed at the command line. */
async function openExportDialog(page: Page, how: "menu" | "typed"): Promise<Locator> {
  if (how === "menu") {
    await page.getByRole("menubar").getByRole("menuitem", { name: "File", exact: true }).click();
    await page.getByRole("menuitem", { name: /^Export(\.\.\.|…)/ }).click();
  } else {
    await typeCommand(page, "export");
  }
  const dialog = page.getByRole("dialog", { name: "Export" });
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  return dialog;
}

async function chooseFormat(page: Page, dialog: Locator, format: Format): Promise<void> {
  await dialog.getByRole("combobox", { name: "Format" }).click();
  await page.getByRole("option", { name: FORMAT_LABEL[format] }).click();
}

async function runExport(page: Page, dialog: Locator, button = "Export"): Promise<Download> {
  const [download] = await Promise.all([
    page.waitForEvent("download", { timeout: EXPORT_TIMEOUT_MS }),
    dialog.getByRole("button", { name: button, exact: true }).click(),
  ]);
  return download;
}

/** Pixels of a PNG (decoded by the browser) darker than paper white. */
async function inkInPng(page: Page, png: Buffer): Promise<number> {
  return await page.evaluate(async (b64) => {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
    const ctx = canvas.getContext("2d");
    if (ctx === null) return 0;
    ctx.drawImage(bitmap, 0, 0);
    const data = ctx.getImageData(0, 0, bitmap.width, bitmap.height).data;
    let ink = 0;
    for (let i = 0; i < data.length; i += 4) if ((data[i] ?? 255) < 200) ink += 1;
    return ink;
  }, png.toString("base64"));
}

async function check(page: Page, format: Format, file: Buffer): Promise<void> {
  switch (format) {
    case "pdf":
      expect(file.subarray(0, 5).toString("latin1")).toBe("%PDF-");
      expect(file.toString("latin1")).toContain("%%EOF");
      expect(file.length).toBeGreaterThan(500);
      break;
    case "png":
      expect(file.subarray(0, 4).toString("latin1")).toBe("\x89PNG");
      expect(await inkInPng(page, file)).toBeGreaterThan(500);
      break;
    case "svg": {
      const text = file.toString("utf8");
      expect(text.startsWith("<svg")).toBe(true);
      expect((text.match(/<(polyline|path|polygon)\b/g) ?? []).length).toBeGreaterThan(20);
      break;
    }
    case "dxf":
      expect(file.toString("latin1")).toContain("ENTITIES");
      expect(file.toString("latin1").trimEnd().endsWith("EOF")).toBe(true);
      break;
  }
}

for (const sample of SAMPLES) {
  test(`${sample} exports as PDF, PNG, SVG and DXF from the dialog and the command line`, async ({
    page,
  }) => {
    test.setTimeout(480_000);
    await openWorkbench(page);
    await openFile(page, sample, await readFile(join(SAMPLES_DIR, sample)));
    await expect(canvasHost(page)).toHaveAttribute("data-entities", /^[1-9]\d*$/, { timeout: 60_000 });
    const count = await entities(page);
    const stem = sample.replace(/\.dxf$/, "");
    const formats: Format[] = ["pdf", "png", "svg", "dxf"];
    for (const [i, format] of formats.entries()) {
      const dialog = await openExportDialog(page, i % 2 === 0 ? "menu" : "typed");
      await chooseFormat(page, dialog, format);
      await expect(dialog.getByRole("textbox", { name: "File name" })).toHaveValue(`${stem}.${format}`);
      if (format === "png") {
        await dialog.getByRole("combobox", { name: "Resolution" }).click();
        await page.getByRole("option", { name: "72 dpi" }).click();
      }
      const download = await runExport(page, dialog);
      expect(download.suggestedFilename()).toBe(`${stem}.${format}`);
      const file = await readFile(await download.path());
      await check(page, format, file);
      await expect(dialog).toBeHidden();
      await expect.poll(() => historyText(page)).toContain(`Exported ${stem}.${format}`);
      if (format === "dxf") {
        // The DXF round-trips: opened again, it has the same objects.
        await openFile(page, `reopened-${stem}.dxf`, file);
        await expect.poll(() => entities(page), { timeout: 60_000 }).toBe(count);
      }
      await download.delete();
    }
  });
}

test("PLOT, EXPORTPDF and PREVIEW typed at the command line open the dialog (QA1-003)", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "circle 0,0 25");
  await typeCommand(page, "plot");
  let dialog = page.getByRole("dialog", { name: "Plot" });
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  await expect.poll(() => historyText(page)).toContain("Command: PLOT");
  await expect(dialog.getByRole("combobox", { name: "Printer or plotter" })).toContainText("PDF");
  const download = await runExport(page, dialog, "Plot");
  expect(download.suggestedFilename()).toMatch(/\.pdf$/);
  await check(page, "pdf", await readFile(await download.path()));
  await download.delete();

  await typeCommand(page, "exportpdf");
  dialog = page.getByRole("dialog", { name: "Export" });
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  await expect(dialog.getByRole("combobox", { name: "Format" })).toContainText("PDF");
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();

  await typeCommand(page, "preview");
  dialog = page.getByRole("dialog", { name: "Plot Preview" });
  const img = dialog.getByRole("img", { name: "Plot preview, full size" });
  await expect(img).toBeVisible({ timeout: EXPORT_TIMEOUT_MS });
  await expect.poll(() => img.evaluate((el) => (el as HTMLImageElement).naturalWidth)).toBeGreaterThan(100);
});

test("a large drawing stays editable while it exports, and Cancel stops an export", async ({ page }) => {
  test.setTimeout(600_000);
  const dxf = generateDxf({ bytes: 20 * 1024 * 1024 });
  await openWorkbench(page);
  await openFile(page, "large.dxf", Buffer.from(dxf.text, "latin1"));
  await expect.poll(() => entities(page), { timeout: 120_000 }).toBe(dxf.entities);
  const load = loadavg();

  // PDF of the whole drawing, sent to the background once the export worker has the snapshot.
  let downloaded: number | null = null;
  page.on("download", () => {
    downloaded ??= Date.now();
  });
  const pdfDownload = page.waitForEvent("download", { timeout: EXPORT_TIMEOUT_MS * 2 });
  let dialog = await openExportDialog(page, "typed");
  const started = Date.now();
  await dialog.getByRole("button", { name: "Export", exact: true }).click();
  await expect(dialog.getByRole("status")).toContainText(/Reading the drawing|Making the file/, {
    timeout: EXPORT_TIMEOUT_MS,
  });
  const inWorker = Date.now();
  await dialog.getByRole("button", { name: "Run in Background" }).click();
  await expect(dialog).toBeHidden();

  // A LINE while the export runs: the editing engine answers at once.
  const lineStart = Date.now();
  await typeCommand(page, "line 10,10 2000,2000");
  await page.keyboard.press("Enter");
  await expect.poll(() => entities(page), { timeout: 60_000 }).toBe(dxf.entities + 1);
  const lineDone = Date.now();
  expect(downloaded, "the LINE completed before the export finished").toBeNull();

  const download = await pdfDownload;
  const done = downloaded ?? Date.now();
  await check(page, "pdf", await readFile(await download.path()));
  await download.delete();
  const timing =
    `20 MB drawing (${dxf.entities} entities), load ${load.map((l) => l.toFixed(2)).join(" ")}: ` +
    `snapshot in the export worker ${inWorker - started} ms after Export, LINE typed and committed in ` +
    `${lineDone - lineStart} ms while exporting, PDF downloaded ${done - started} ms after Export`;
  test.info().annotations.push({ type: "timing", description: timing });
  // Printed for docs/performance.md (judged only on a quiet machine: load5 below 4).
  process.stdout.write(`${timing}\n`);

  // Cancel a PNG at a high resolution: no file, the history says so, and editing goes on.
  let cancelled = false;
  page.on("download", () => {
    cancelled = true;
  });
  dialog = await openExportDialog(page, "menu");
  await chooseFormat(page, dialog, "png");
  await dialog.getByRole("combobox", { name: "Resolution" }).click();
  await page.getByRole("option", { name: "600 dpi" }).click();
  await dialog.getByRole("button", { name: "Export", exact: true }).click();
  await expect(dialog.getByRole("status")).toContainText(/Reading the drawing|Making the file/, {
    timeout: EXPORT_TIMEOUT_MS,
  });
  await dialog.getByRole("button", { name: "Cancel Export" }).click();
  await expect.poll(() => historyText(page)).toContain("The export of large.png was cancelled.");
  await expect(dialog.getByRole("progressbar")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await typeCommand(page, "circle 0,0 50");
  await expect.poll(() => entities(page), { timeout: 60_000 }).toBe(dxf.entities + 2);
  expect(cancelled).toBe(false);
});
