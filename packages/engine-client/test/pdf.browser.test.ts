// The PDF reader as the browser runs it: its own worker and wasm module, on a file the test writes.
import type { PdfProgress } from "@bidcad/protocol";
import { expect, it } from "vitest";
import { openPdf, PdfError } from "../src/pdf/reader.ts";

/** A PDF file with these objects, numbered from 1; the first is the catalog. */
function pdf(objects: string[]): Uint8Array<ArrayBuffer> {
  let text = "%PDF-1.7\n";
  const at = objects.map((o, i) => {
    const here = text.length;
    text += `${i + 1} 0 obj\n${o}\nendobj\n`;
    return here;
  });
  const table = text.length;
  text += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const a of at) text += `${String(a).padStart(10, "0")} 00000 n \n`;
  text += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`;
  return new TextEncoder().encode(text);
}
const stream = (s: string) => `<< /Length ${s.length} >>\nstream\n${s}\nendstream`;
const page = (content: number) =>
  `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 2592 1728] /Contents ${content} 0 R /Resources << /Font << /F1 3 0 R >> >> >>`;
const words = (x: number, y: number, size: number, t: string) =>
  `BT /F1 ${size} Tf ${x} ${y} Td (${t}) Tj ET\n`;

/** What `pdf.import` finds in a plan. */
async function unpacked(plan: ArrayBuffer): Promise<string> {
  const text = new Blob([plan]).stream().pipeThrough(new DecompressionStream("deflate"));
  return new Response(text).text();
}

it("lists the sheets of a plan and draws them", async () => {
  let plan = "0 g 0 0 1296 864 re f\n1 w\n";
  for (let i = 0; i < 50; i++) plan += `${300 + 9 * i} 900 m ${500 + 9 * i} 1500 l S\n`;
  plan += words(200, 1600, 12, "SCALE: 1:50");
  plan += words(2300, 420, 8, "SHEET TITLE") + words(2300, 380, 20, "FLOOR PLAN");
  plan += words(2300, 300, 8, "SHEET NUMBER") + words(2300, 230, 50, "A-101");
  const file = pdf([
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Count 2 /Kids [4 0 R 6 0 R] >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    page(5),
    stream(plan),
    page(7),
    stream(""),
  ]);
  const reader = await openPdf(new File([file], "plan.pdf"));
  expect(reader.about.count).toBe(2);
  const { sheets } = await reader.sheets();
  expect(sheets[0]).toMatchObject({
    number: "A-101",
    title: "FLOOR PLAN",
    width: 36,
    height: 24,
    paper: "ARCH D",
    kind: "lines",
    scales: ["1:50"],
  });
  expect(sheets[1]?.kind).toBe("empty");
  const p = await reader.picture(1, 240);
  expect([p.width, p.height]).toEqual([240, 160]);
  const red = (x: number, y: number) => p.rgba[(y * p.width + x) * 4] ?? -1;
  // Filled in the lower left quarter.
  expect([red(20, 140), red(20, 20), red(200, 100)]).toEqual([0, 255, 255]);
  // The sheet as objects: packed, with what is being done on the way.
  const told: PdfProgress[] = [];
  const packed = await reader.convert({ sheets: [1] }, { onProgress: (p) => told.push(p) });
  expect(await unpacked(packed)).toContain("FLOOR PLAN");
  const shares = told.map((p) => p.fraction);
  expect(told[0]).toMatchObject({ stage: "converting", sheet: 1, of: 1 });
  expect(shares.length).toBeGreaterThan(1);
  expect(shares).toEqual([...shares].sort((a, b) => a - b));
  const none = await reader.convert({ sheets: [7] }).catch((e: unknown) => e);
  expect(none).toBeInstanceOf(PdfError);
  // The reader goes on after an error.
  expect((await reader.picture(2, 60)).width).toBe(60);
  reader.close();
});

it("refuses what is no PDF with a plain message", async () => {
  const failed = await openPdf(new TextEncoder().encode("AC1032 a drawing")).catch((e: unknown) => e);
  expect(failed).toBeInstanceOf(PdfError);
  expect((failed as PdfError).code).toBe("not-pdf");
  expect((failed as PdfError).message).not.toContain("\n");
});
