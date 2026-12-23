// What the page and the worker that makes a video tell each other.
import type { View3dInfo } from "@bidcad/protocol";
import type { Encoding } from "./codecs.ts";

/** Numbers of an image in the bytes of `view3d.film` (`Film3dFile`). */
export const FILM_NUMBERS = 14;

/** How the 3D view is drawn, for the images of a video. */
export interface FilmLook {
  view: View3dInfo;
  layers: [string, number[]][];
  /** The colours of the page around the model (`CanvasTheme`). */
  theme: unknown;
}

export interface FilmScene {
  /** The bytes of `view3d.scene`. */
  scene: ArrayBuffer;
  /** The bytes of `view3d.film`: `FILM_NUMBERS` doubles for each image. */
  poses: ArrayBuffer;
  look: FilmLook;
  wasmUrl?: string;
  /** Draw with WebGL2, or with the 2D canvas (tests). */
  gpu?: string;
}

export type VideoRequest =
  | {
      type: "open";
      width: number;
      height: number;
      fps: number;
      frames: number;
      encoding: Encoding;
      /** Where to write it; memory without it. */
      file: FileSystemFileHandle | null;
      /** Draw the images here from the 3D view; without it they come as `frame`. */
      film: FilmScene | null;
      /** Longest side of the previews, and the time between them, ms. */
      previewSize: number;
      previewEveryMs: number;
    }
  | { type: "frame"; index: number; frame: VideoFrame | ImageBitmap }
  | { type: "control"; what: "pause" | "resume" | "cancel" };

export type VideoReply =
  /** `drawn`: what draws the images. */
  | { type: "open"; drawn: string }
  /** Images that are in the video; room for so many more from the page. */
  | { type: "progress"; done: number; bytes: number; room: number }
  | { type: "preview"; index: number; image: ImageBitmap }
  | { type: "done"; blob: Blob | null; bytes: number }
  | { type: "failed"; reason: "encoder" | "file" | "gpu" | "crash" | "cancelled"; message: string };
