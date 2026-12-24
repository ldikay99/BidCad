// A reader of the shape of the engine client's, for tests: sheets made up, pictures drawn here, nothing read.
import { PdfError } from "@bidcad/engine-client";
import type {
  PdfImportOptions,
  PdfOpener,
  PdfPixels,
  PdfProgress,
  PdfReaderLike,
  PdfSheet,
} from "./contract.ts";

export function fakeSheet(sheet: number, extra: Partial<PdfSheet> = {}): PdfSheet {
  return {
    sheet,
    label: String(sheet),
    number: `A-${100 + sheet}`,
    title: `PLAN ${sheet}`,
    width: 36,
    height: 24,
    paper: "ARCH D",
    kind: "lines",
    lines: 100,
    texts: 10,
    pictures: 0,
    objects: 110,
    scales: ['1/4" = 1\'-0"'],
    ...extra,
  };
}

export function fakeSet(
  count: number,
  change: (sheet: number) => Partial<PdfSheet> = () => ({}),
): PdfSheet[] {
  return Array.from({ length: count }, (_, i) => fakeSheet(i + 1, change(i + 1)));
}

/** A white sheet with a frame and a few walls, so that pictures look like plans. */
export function fakePixels(sheet: number, side: number): PdfPixels {
  const width = Math.max(1, Math.round(side));
  const height = Math.max(1, Math.round((side * 2) / 3));
  const rgba = new Uint8ClampedArray(new ArrayBuffer(width * height * 4));
  rgba.fill(255);
  const line = Math.max(1, Math.round(width / 300));
  const box = (x0: number, y0: number, x1: number, y1: number) => {
    const put = (x: number, y: number) => {
      const at = (y * width + x) * 4;
      rgba[at] = 40;
      rgba[at + 1] = 40;
      rgba[at + 2] = 48;
    };
    const [l, t, r, b] = [x0 * width, y0 * height, x1 * width, y1 * height].map(Math.round) as [
      number,
      number,
      number,
      number,
    ];
    for (let k = 0; k < line; k++) {
      for (let x = l; x < r; x++) {
        put(x, t + k);
        put(x, b - 1 - k);
      }
      for (let y = t; y < b; y++) {
        put(l + k, y);
        put(r - 1 - k, y);
      }
    }
  };
  box(0.02, 0.03, 0.98, 0.97);
  box(0.74, 0.03, 0.98, 0.97);
  const shift = (sheet % 5) * 0.04;
  box(0.1, 0.15, 0.4 + shift, 0.75);
  box(0.4 + shift, 0.15, 0.66, 0.5);
  box(0.4 + shift, 0.5, 0.66, 0.75);
  return { width, height, rgba };
}

export interface FakeReader extends PdfReaderLike {
  /** `[sheet, side]` of every picture asked for. */
  readonly asked: Array<[number, number]>;
  readonly conversions: PdfImportOptions[];
  closed: boolean;
}

export interface FakeFile {
  sheets: PdfSheet[];
  /** It asks for this one. */
  password?: string;
  /** Opening fails with this. */
  broken?: PdfError;
  /** Holds the conversion until it resolves (to see progress, or to stop it). */
  hold?: Promise<void>;
  /** The conversion fails with this. */
  refuses?: Error;
}

export interface FakeOpener {
  readonly open: PdfOpener;
  readonly readers: FakeReader[];
  /** The passwords it was given, one per try. */
  readonly passwords: Array<string | undefined>;
}

export function fakeOpener(file: FakeFile): FakeOpener {
  const readers: FakeReader[] = [];
  const passwords: Array<string | undefined> = [];
  const open: PdfOpener = async (_blob, { password }) => {
    passwords.push(password);
    if (file.broken !== undefined) throw file.broken;
    if (file.password !== undefined && password !== file.password) {
      throw password === undefined
        ? new PdfError("password", "This file asks for a password.")
        : new PdfError("wrong-password", "That password is not right.");
    }
    const reader = fakeReader(file);
    readers.push(reader);
    return reader;
  };
  return { open, readers, passwords };
}

export function fakeReader(file: FakeFile): FakeReader {
  const asked: Array<[number, number]> = [];
  const conversions: PdfImportOptions[] = [];
  const reader: FakeReader = {
    asked,
    conversions,
    closed: false,
    about: { count: file.sheets.length, sheets: [], layers: [] },
    async sheets(onSheet, options) {
      let done = 0;
      for (const sheet of file.sheets) {
        if (options?.signal?.aborted) throw new PdfError("stopped", "Stopped.");
        onSheet?.(sheet, ++done, file.sheets.length);
      }
      return { ...reader.about, sheets: file.sheets };
    },
    async picture(sheet, side, options) {
      asked.push([sheet, side]);
      await Promise.resolve();
      if (options?.signal?.aborted) throw new PdfError("stopped", "Stopped.");
      return fakePixels(sheet, side);
    },
    async convert(request, listen) {
      const options: PdfImportOptions = { layers: "auto", leaveOut: [], separate: true, ...request };
      conversions.push(options);
      const progress: PdfProgress = {
        stage: "converting",
        sheet: options.sheets[0] ?? 0,
        done: 0,
        of: options.sheets.length,
        fraction: 0.5,
      };
      listen?.onProgress?.(progress);
      if (file.hold !== undefined) {
        const stopped = new Promise<never>((_, reject) => {
          listen?.signal?.addEventListener("abort", () => reject(new PdfError("stopped", "Stopped.")), {
            once: true,
          });
        });
        await Promise.race([file.hold, stopped]);
      }
      if (file.refuses !== undefined) throw file.refuses;
      return new TextEncoder().encode(`plan:${options.sheets.join(",")}`).buffer;
    },
    close() {
      reader.closed = true;
    },
  };
  return reader;
}
