// What the page and the darkroom's worker tell each other.

import type { AsideFile } from "../aside.ts";

export type FileFormat = "png" | "png16" | "jpeg" | "webp";

export interface FileOptions {
  format: FileFormat;
  /** JPEG and WebP: 1 to 100. */
  quality?: number;
  /** Where the picture shows only sky it is transparent (PNG and WebP). */
  transparent?: boolean;
  /** Written into the file for printing: dots per inch (not WebP: it has no place for it). */
  dpi?: number;
}

export type DarkroomRequest =
  | { type: "load"; card: boolean; wasmUrl?: string }
  /** `light`: eight bytes a pixel. */
  | { type: "open"; picture: number; width: number; height: number; light: ArrayBuffer | AsideFile }
  /** Its light goes from the memory to the disk: it is needed less often now. */
  | { type: "aside"; picture: number }
  | { type: "close"; picture: number }
  /**
   * Of one place where pictures are shown only the newest is made. The processor makes it no larger than `side`
   * pixels (0: whole), to keep up with a slider.
   */
  | { type: "show"; id: number; picture: number; grade: string; seed: number; place: string; side: number }
  /** The same picture small, with each of these. */
  | { type: "small"; id: number; picture: number; grades: string[]; side: number }
  | { type: "automatic"; id: number; picture: number; grade: string }
  | { type: "file"; id: number; picture: number; grade: string; seed: number; options: FileOptions };

export type DarkroomReply =
  | { type: "loaded"; card: string }
  | { type: "images"; id: number; images: ImageBitmap[] }
  | { type: "text"; id: number; text: string }
  | { type: "file"; id: number; blob: Blob }
  | { type: "failed"; id: number; message: string }
  /** The worker cannot work at all. */
  | { type: "refused"; message: string };
