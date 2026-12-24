// Who reads PDF files. The reader of the engine client (a worker with a wasm module of its own) is what the
// product uses; tests put their own in its place.
import { openPdf } from "@bidcad/engine-client";
import type { PdfOpener } from "./contract.ts";

let current: PdfOpener = openPdf;

export function pdfOpener(): PdfOpener {
  return current;
}

/** For tests (and hosts that read elsewhere); `undefined` puts the default back. */
export function setPdfOpener(opener: PdfOpener | undefined): void {
  current = opener ?? openPdf;
}
