/** Samples at least of a frame that gets no help from those before. */
export const ALONE = 16;

/** How many times the card makes a frame of few `samples` that gets no help, each time with other rays. */
export function timesOf(samples: number): number {
  return Math.max(1, Math.ceil(ALONE / samples));
}
