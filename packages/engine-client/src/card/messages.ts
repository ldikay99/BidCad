// What the page and the worker of the graphics card tell each other.
import type { LiveSpec } from "./live.ts";
import type { CardCamera, PictureSpec } from "./studio.ts";

export type CardRequest =
  /**
   * Sent again, it puts another scene in place of the first. `tracks`: those of the tour (JSON) when it is for a film in
   * which something moves; the frames then have it where it is at their `time`.
   */
  | { type: "open"; scene: ArrayBuffer; tracks?: string; wasmUrl?: string }
  | {
      type: "picture";
      id: number;
      spec: PictureSpec;
      previewSize: number;
      previewEveryMs: number;
      /** Samples of the first preview, and how many times longer each wait is than the last. */
      previewFrom?: number;
      previewSlower?: number;
      /** Send the light of the finished picture too. */
      light?: boolean;
      /** Keep it here for `grade`. */
      keep?: boolean;
    }
  /** Another grade for a picture on its way, or for the last one that was made: a `graded` answers. */
  | { type: "grade"; id: number; grade: string }
  /** The light of the picture that `grade` changes: a `light` answers. */
  | { type: "light"; id: number }
  /** Times in microseconds, as video encoders count them. */
  | { type: "frame"; id: number; spec: PictureSpec; timestamp: number; duration: number }
  /** The next frame begins another take. */
  | { type: "cut" }
  | { type: "control"; id: number; what: "pause" | "resume" | "stop" | "cancel" }
  | { type: "live"; canvas: OffscreenCanvas | null; spec: LiveSpec }
  | { type: "look"; camera?: CardCamera; spec?: Partial<LiveSpec> }
  | { type: "close" };

export type CardReply =
  | { type: "open"; card: string }
  /** `card`: it is the card that cannot, not the scene that is wrong. */
  | { type: "refused"; card: boolean; message: string }
  /** `samples`: those that every pixel has, when that changed. */
  | { type: "progress"; id: number; fraction: number; samples: number | null }
  | { type: "preview"; id: number; samples: number; image: ImageBitmap }
  | {
      type: "picture";
      id: number;
      samples: number;
      blob: Blob | null;
      image: ImageBitmap;
      light: ArrayBuffer | null;
    }
  | { type: "graded"; id: number; image: ImageBitmap }
  /** `light`: `null` when there is none just now. */
  | { type: "light"; id: number; width: number; height: number; light: ArrayBuffer | null }
  | { type: "frame"; id: number; frame: VideoFrame }
  | { type: "live"; samples: number; ms: number }
  /** `card`: the card stopped or has no room. */
  | { type: "failed"; id: number; reason: "cancelled" | "card" | "crash"; message: string };
