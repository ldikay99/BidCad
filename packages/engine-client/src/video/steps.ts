// How much the images of a video have, in four steps, by the names `model3d.tour.video` gives them.
import type { VideoParts } from "./messages.ts";

export const VIDEO_STEPS = ["draft", "fast", "high", "realistic"] as const;
export type VideoStep = (typeof VIDEO_STEPS)[number];

/** What a step is made of; the same as `Parts::of` in `crates/film/src/shoot.rs`. */
export function stepOptions(step: VideoStep): {
  picture: "view" | "realistic";
  parts?: VideoParts;
  motionBlur: number;
} {
  switch (step) {
    case "draft": {
      const parts = {
        shadows: false,
        contact: false,
        patterns: false,
        living: false,
        lens: false,
        glow: false,
      };
      return { picture: "view", parts, motionBlur: 0 };
    }
    case "fast":
      return { picture: "view", parts: { contact: false, glow: false }, motionBlur: 0 };
    case "high":
      return { picture: "view", motionBlur: 0.5 };
    case "realistic":
      return { picture: "realistic", motionBlur: 0.5 };
  }
}
