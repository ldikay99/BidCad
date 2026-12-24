import { useEffect, useState } from "react";
import { errorText } from "../dialogs/common/errors.ts";
import { errorCode, type PdfReaderLike, type PdfSheet } from "./contract.ts";
import { pdfOpener } from "./opener.ts";
import { PictureCache } from "./pictures.ts";

/** An open file: its sheets come one after the other. */
export interface OpenedFile {
  readonly phase: "open";
  readonly reader: PdfReaderLike;
  readonly pictures: PictureCache;
  readonly count: number;
  /** By place in the file; a sheet not read yet is absent. */
  readonly sheets: ReadonlyMap<number, PdfSheet>;
  /** Why the rest of the sheets could not be read. */
  readonly failed: string | null;
}

export type FileState =
  | { readonly phase: "opening" }
  | { readonly phase: "password"; readonly wrong: boolean }
  | { readonly phase: "error"; readonly message: string }
  | OpenedFile;

export interface Sheets {
  readonly state: FileState;
  /** Tries again with a password. */
  unlock(password: string): void;
}

/** Opens `file` with the reader and collects its sheets; closes the reader when done with it. */
export function useSheets(file: File): Sheets {
  const [attempt, setAttempt] = useState<{ password: string | undefined; n: number }>({
    password: undefined,
    n: 0,
  });
  const [state, setState] = useState<FileState>({ phase: "opening" });

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    const { password } = attempt;
    let reader: PdfReaderLike | null = null;
    let frame = 0;
    setState({ phase: "opening" });
    const run = async () => {
      let pictures: PictureCache;
      try {
        reader = await pdfOpener()(file, password === undefined ? { signal } : { password, signal });
        if (signal.aborted) {
          reader.close();
          return;
        }
        pictures = new PictureCache(reader);
      } catch (e) {
        if (signal.aborted) return;
        const code = errorCode(e);
        if (code === "password" || code === "wrong-password") {
          setState({ phase: "password", wrong: code === "wrong-password" || password !== undefined });
        } else setState({ phase: "error", message: errorText(e) });
        return;
      }
      const opened = reader;
      const count = opened.about.count;
      const sheets = new Map<number, PdfSheet>();
      const show = (failed: string | null) => {
        frame = 0;
        setState({ phase: "open", reader: opened, pictures, count, sheets: new Map(sheets), failed });
      };
      show(null);
      let failed: string | null = null;
      try {
        await opened.sheets(
          (sheet) => {
            sheets.set(sheet.sheet, sheet);
            // Many sheets arrive fast: the window draws once per frame.
            if (frame === 0 && !signal.aborted) frame = requestAnimationFrame(() => show(null));
          },
          { signal },
        );
      } catch (e) {
        failed = errorText(e);
      }
      cancelAnimationFrame(frame);
      if (!signal.aborted) show(failed);
    };
    void run();
    return () => {
      controller.abort();
      cancelAnimationFrame(frame);
      reader?.close();
    };
  }, [file, attempt]);

  return {
    state,
    unlock: (password) => setAttempt((a) => ({ password, n: a.n + 1 })),
  };
}
