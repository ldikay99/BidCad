// What the page and the worker that makes a video tell each other.
import type { View3dInfo } from "@bidcad/protocol";
import type { Encoding } from "./codecs.ts";

/** Numbers of an image in the bytes of `view3d.film` (`Film3dFile`). */
export const FILM_NUMBERS = 15;

/**
 * What the images of a quick video have besides the model; all of it when left out. Each part takes time, so a
 * draft leaves some away.
 */
export interface VideoParts {
  shadows?: boolean;
  /** The patterns of materials, else their plain colours. */
  patterns?: boolean;
  /** Darker corners and contacts. */
  contact?: boolean;
  /** Layers and movement of living materials. */
  living?: boolean;
  /** Light around what is brighter than white. */
  glow?: boolean;
  /** Depth of field, where the camera has an f-number. */
  lens?: boolean;
  /** Pictures added up to one image: 1 (usual) to 24, for smoother edges and shadows. */
  pictures?: number;
}

/** How the 3D view is drawn, for the images of a video. */
export interface FilmLook {
  view: View3dInfo;
  parts?: VideoParts;
  layers: [string, number[]][];
  /** The colours of the page around the model (`CanvasTheme`). */
  theme: unknown;
  /** What opens in the tour (`Film3dFile.tracks`). */
  tracks?: string;
}

export interface FilmScene {
  /** The bytes of `view3d.scene`. */
  scene: ArrayBuffer;
  /** The bytes of `view3d.film`: `FILM_NUMBERS` doubles for each image. */
  poses: ArrayBuffer;
  /** How much of the time of an image the shutter is open. */
  shutter: number;
  look: FilmLook;
  wasmUrl?: string;
  /** Draw with WebGL2, or with the 2D canvas (tests). */
  gpu?: string;
}

/** Where the time of a video went, ms: getting ready (all of the first image), handing drawing to the card, taking the images, waiting for the card and the encoder, and all of it from the first image on. */
export interface VideoSpent {
  ready: number;
  draw: number;
  take: number;
  wait: number;
  all: number;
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
      /** Say when the work on each image begins. */
      measure: boolean;
    }
  | { type: "frame"; index: number; frame: VideoFrame | ImageBitmap }
  | { type: "control"; what: "pause" | "resume" | "finish" | "cancel" };

export type VideoReply =
  /** `drawn`: what draws the images. */
  | { type: "open"; drawn: string }
  /** The work on the next image begins, or that on the last one is done: ms since 1970. */
  | { type: "begun"; at: number }
  /** Images that are in the video; room for so many more from the page. */
  | { type: "progress"; done: number; bytes: number; room: number }
  | { type: "preview"; index: number; image: ImageBitmap }
  | { type: "done"; blob: Blob | null; bytes: number; frames: number; spent: VideoSpent }
  | { type: "failed"; reason: "encoder" | "file" | "gpu" | "crash" | "cancelled"; message: string };
