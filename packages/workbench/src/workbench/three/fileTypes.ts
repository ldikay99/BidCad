/*
 * The files a finished picture can be saved as. The render gives a PNG; the other types are written from
 * it, so changing the type never renders again.
 */

export const FILE_TYPES = ["png", "jpeg", "webp"] as const;
export type FileType = (typeof FILE_TYPES)[number];

export const EXTENSIONS: Readonly<Record<FileType, string>> = { png: "png", jpeg: "jpg", webp: "webp" };

export class UnsupportedFileType extends Error {
  override readonly name = "UnsupportedFileType";
}

/** What was already written of a picture; it goes when the picture goes. */
const written = new WeakMap<Blob, Map<string, Promise<Blob>>>();

async function convert(png: Blob, type: FileType, quality: number): Promise<Blob> {
  const image = await createImageBitmap(png);
  try {
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext("2d");
    if (context === null) throw new Error("The picture could not be drawn.");
    context.drawImage(image, 0, 0);
    const mime = `image/${type}`;
    const blob = await canvas.convertToBlob({ type: mime, quality: quality / 100 });
    // A browser that cannot write a type answers with a PNG instead.
    if (blob.type !== mime) throw new UnsupportedFileType(type);
    return blob;
  } finally {
    image.close();
  }
}

/** The picture as a file of this type; `quality` is a percent and does not matter for PNG. */
export function encodePicture(png: Blob, type: FileType, quality: number): Promise<Blob> {
  if (type === "png") return Promise.resolve(png);
  let known = written.get(png);
  if (known === undefined) {
    known = new Map();
    written.set(png, known);
  }
  const key = `${type} ${quality}`;
  let file = known.get(key);
  if (file === undefined) {
    file = convert(png, type, quality);
    known.set(key, file);
    // A failure is not kept: it may work another time.
    file.catch(() => known.delete(key));
  }
  return file;
}

/** A file size for people: "820 KB", "1.4 MB". */
export function fileSizeText(bytes: number, locale: string): string {
  const format = (n: number, unit: "kilobyte" | "megabyte", digits: number) =>
    new Intl.NumberFormat(locale, { style: "unit", unit, maximumFractionDigits: digits }).format(n);
  return bytes < 999_500
    ? format(Math.max(1, Math.round(bytes / 1000)), "kilobyte", 0)
    : format(bytes / 1_000_000, "megabyte", 1);
}
