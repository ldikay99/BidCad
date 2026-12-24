// A PDF plan in the production bundle with the real reader and the real engine: the reader's module comes with
// the first PDF, only the marked sheet becomes objects, and one undo takes them away. The PDF is made here.
import { expect, test } from "@playwright/test";
import { entities, openWorkbench, typeCommand } from "../support/workbench.ts";

/** A PDF of 17 x 11 in sheets, one per content stream. */
function pdf(sheets: readonly string[]): Buffer {
  const pages = sheets.map((_, i) => `${4 + i * 2} 0 R`).join(" ");
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    `<< /Type /Pages /Kids [${pages}] /Count ${sheets.length} >>`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ...sheets.flatMap((content, i) => [
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1224 792] /Resources << /Font << /F1 3 0 R >> >> /Contents ${5 + i * 2} 0 R >>`,
      `<< /Length ${content.length} >>\nstream\n${content}\nendstream`,
    ]),
  ];
  let text = "%PDF-1.7\n";
  const offsets = objects.map((body, i) => {
    const at = text.length;
    text += `${i + 1} 0 obj\n${body}\nendobj\n`;
    return at;
  });
  const table = offsets.map((at) => `${String(at).padStart(10, "0")} 00000 n \n`).join("");
  const start = text.length;
  text += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${table}`;
  text += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`;
  return Buffer.from(text, "latin1");
}

/** A room with a partition and the scale written under it. */
const plan = (partition: number) =>
  [
    "2 w 144 216 576 432 re S",
    `${partition} 216 m ${partition} 648 l S`,
    `BT /F1 12 Tf 144 180 Td (SCALE: 1/4" = 1'-0") Tj ET`,
  ].join("\n");

test("imports the marked sheet of a PDF and undoes it at once", async ({ page }) => {
  test.setTimeout(180_000);
  const loaded: string[] = [];
  page.on("request", (r) => loaded.push(r.url()));
  await openWorkbench(page);
  const before = await entities(page);
  expect(loaded.filter((u) => /bidcad_wasm_pdf|pdfWorker|PdfWindow/.test(u))).toEqual([]);

  await page.getByRole("menuitem", { name: "File" }).click();
  const [chooser] = await Promise.all([
    page.waitForEvent("filechooser"),
    page.getByRole("menuitem", { name: /^Import PDF/ }).click(),
  ]);
  await chooser.setFiles({
    name: "rooms.pdf",
    mimeType: "application/pdf",
    buffer: pdf([plan(360), plan(504)]),
  });

  const dialog = page.getByRole("dialog", { name: "Import PDF: rooms.pdf" });
  await expect(dialog.getByText("2 sheets in this file")).toBeVisible({ timeout: 60_000 });
  await expect(dialog.getByRole("option")).toHaveCount(2);
  await expect(dialog.getByRole("button", { name: "Convert sheets" })).toBeDisabled();
  await dialog.getByRole("option").nth(1).locator("[data-mark]").click();
  await dialog.getByRole("button", { name: "Convert 1 sheet" }).click();

  const report = page.getByRole("region", { name: "PDF import report" });
  await expect(report).toBeVisible({ timeout: 60_000 });
  await expect(dialog).toBeHidden();
  await expect.poll(() => entities(page)).toBeGreaterThan(before);
  await typeCommand(page, "u");
  await expect.poll(() => entities(page)).toBe(before);
});
