// What the window needs of the reader of PDF plans (`@bidcad/engine-client`) and of the types that reader and
// the commands `pdf.*` share (`@bidcad/protocol`, from `crates/pdf/src/contract.rs`).
import { PdfError, type PdfReader } from "@bidcad/engine-client";

export type { PdfPixels } from "@bidcad/engine-client";
export type {
  PdfConverted,
  PdfDoubt,
  PdfImported,
  PdfImportOptions,
  PdfProgress,
  PdfSheet,
  PdfSheetKind,
  PdfSheets,
  PdfView,
} from "@bidcad/protocol";

/** An open PDF file: the part of the engine client's reader that the window uses. */
export type PdfReaderLike = Pick<PdfReader, "about" | "sheets" | "picture" | "convert" | "close">;

export type PdfOpener = (
  file: Blob,
  options: { password?: string; signal?: AbortSignal },
) => Promise<PdfReaderLike>;

/** The code of a reader's error, or `failed` for anything else. */
export function errorCode(e: unknown): string {
  return e instanceof PdfError ? e.code : "failed";
}
