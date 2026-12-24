// The small pictures of the strip: kept for what was seen lately, the oldest freed, so that a set of hundreds
// of sheets does not fill the memory.
import type { PdfPixels, PdfReaderLike } from "./contract.ts";

/** Longer side of a small picture, pixels. */
export const THUMB_SIDE = 320;

/** About a hundred and sixty small pictures. */
export const PICTURE_BYTES = 40 << 20;

export class PictureCache {
  readonly #reader: Pick<PdfReaderLike, "picture">;
  readonly #limit: number;
  /** Oldest first. */
  readonly #pictures = new Map<number, PdfPixels>();
  #bytes = 0;

  constructor(reader: Pick<PdfReaderLike, "picture">, limit: number = PICTURE_BYTES) {
    this.#reader = reader;
    this.#limit = limit;
  }

  get size(): number {
    return this.#pictures.size;
  }

  /** The picture of a sheet if it is at hand. */
  peek(sheet: number): PdfPixels | undefined {
    const found = this.#pictures.get(sheet);
    if (found !== undefined) {
      this.#pictures.delete(sheet);
      this.#pictures.set(sheet, found);
    }
    return found;
  }

  async get(sheet: number, signal?: AbortSignal): Promise<PdfPixels> {
    const found = this.peek(sheet);
    if (found !== undefined) return found;
    const picture = await this.#reader.picture(sheet, THUMB_SIDE, signal === undefined ? {} : { signal });
    this.#keep(sheet, picture);
    return picture;
  }

  #keep(sheet: number, picture: PdfPixels): void {
    const old = this.#pictures.get(sheet);
    if (old !== undefined) this.#bytes -= old.rgba.byteLength;
    this.#pictures.delete(sheet);
    this.#pictures.set(sheet, picture);
    this.#bytes += picture.rgba.byteLength;
    for (const [key, value] of this.#pictures) {
      if (this.#bytes <= this.#limit || key === sheet) break;
      this.#pictures.delete(key);
      this.#bytes -= value.rgba.byteLength;
    }
  }

  clear(): void {
    this.#pictures.clear();
    this.#bytes = 0;
  }
}
