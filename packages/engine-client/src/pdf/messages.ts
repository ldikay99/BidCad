// What the page and the worker that reads a PDF file say to each other.
import type { PdfImportOptions, PdfProgress, PdfSheet, PdfSheets } from "@bidcad/protocol";

export type PdfWorkerRequest =
  | { type: "open"; id: number; file: Blob; password?: string; wasmUrl?: string }
  | { type: "sheet"; id: number; sheet: number }
  | { type: "picture"; id: number; sheet: number; side: number }
  | { type: "convert"; id: number; options: PdfImportOptions };

export type PdfWorkerMessage =
  /** The file without its sheets. */
  | { type: "open"; id: number; file: PdfSheets }
  | { type: "sheet"; id: number; sheet: PdfSheet }
  | { type: "picture"; id: number; width: number; height: number; pixels: ArrayBuffer }
  /** What the command `pdf.import` takes as its `plan`. */
  | { type: "convert"; id: number; plan: ArrayBuffer }
  | { type: "stage"; id: number; progress: PdfProgress }
  | { type: "progress"; id: number; share: number }
  | { type: "refused"; id: number; code: string; message: string };
