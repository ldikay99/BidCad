// The module `crates/wasm-pdf` (see `../wasm-glue.d.ts`), imported as `#wasm-pdf` by the PDF worker only.
declare module "#wasm-pdf" {
  export default function init(options?: { module_or_path: string | URL }): Promise<unknown>;
  export class PdfFile {
    constructor(bytes: Uint8Array, password?: string);
    /** JSON of `PdfSheets`. */
    summary(): string;
    /** JSON of `PdfSheet`. */
    sheet(sheet: number, listener: { progress(share: number): void }): string;
    /** `options`: JSON of `PdfImportOptions`; `stage` hears JSON of `PdfProgress`. */
    convert(options: string, listener: { stage(progress: string): void }): Uint8Array;
    picture(sheet: number, side: number): SheetPixels;
    free(): void;
  }
  export class SheetPixels {
    private constructor();
    readonly width: number;
    readonly height: number;
    takePixels(): Uint8Array;
    free(): void;
  }
}
