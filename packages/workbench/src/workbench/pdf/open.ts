// The way into the PDF import: which file is being looked at, and the report of the last import. Small on
// purpose: it is part of the first bundle, everything that shows is loaded when a PDF is opened.
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/session.ts";
import type { PdfImported } from "./contract.ts";

export interface PdfState {
  /** The file in the window, if the window is open. */
  job: { readonly id: number; readonly file: File } | null;
  /** What the last import said, until it is dismissed. */
  report: { readonly id: number; readonly result: PdfImported } | null;
}

export type PdfStore = StoreApi<PdfState>;

const STORES = new WeakMap<EngineSession, PdfStore>();
let serial = 0;

export function pdfStore(session: EngineSession): PdfStore {
  let store = STORES.get(session);
  if (store === undefined) {
    store = createStore<PdfState>()(() => ({ job: null, report: null }));
    STORES.set(session, store);
  }
  return store;
}

export function isPdfName(name: string): boolean {
  return /\.pdf$/i.test(name.trim());
}

/** Shows the sheets of `file`. While a window is open, another file does not take its place. */
export function openPdfImport(session: EngineSession, file: File): void {
  const store = pdfStore(session);
  if (store.getState().job !== null) return;
  store.setState({ job: { id: ++serial, file } });
}

export function closePdfImport(session: EngineSession): void {
  pdfStore(session).setState({ job: null });
}

export function showReport(session: EngineSession, result: PdfImported): void {
  pdfStore(session).setState({ report: { id: ++serial, result } });
}

export function dismissReport(session: EngineSession): void {
  pdfStore(session).setState({ report: null });
}

/** Asks for a PDF file with the browser's file chooser (call it in the click or key that asked). */
export function choosePdfFile(chosen: (file: File) => void): void {
  if (typeof document === "undefined") return;
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ".pdf,application/pdf";
  input.hidden = true;
  input.dataset.pdfChooser = "";
  input.addEventListener(
    "change",
    () => {
      const file = input.files?.[0];
      input.remove();
      if (file !== undefined) chosen(file);
    },
    { once: true },
  );
  input.addEventListener("cancel", () => input.remove(), { once: true });
  document.body.append(input);
  input.click();
}

/** File > Import PDF..., and `pdf.import` typed or picked in the command reference. */
export function choosePdf(session: EngineSession): void {
  choosePdfFile((file) => openPdfImport(session, file));
}
