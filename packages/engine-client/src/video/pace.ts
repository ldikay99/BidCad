// How long the images of a video take, told by a few of them. The first images of a run wait for the card: it
// gets pipelines, shadows and textures ready, and the encoder takes some ahead. Only the later ones tell.
import { MAX_WAITING } from "./encode.ts";

/** The images of a run that may wait for what its first one needs: that one, and what the encoder takes ahead. */
export const WARM = MAX_WAITING + 2;
/** The images of a run. */
export const RUN = WARM + 12;
/** So many later images tell something, also when the run was not finished. */
const FEW = 5;
/** The number is steady when two places of the video differ by so much at most. */
const STEADY = 0.15;
/** Nobody waits longer than this for a better number, ms from the first image that tells something. */
const LONG = 4000;

export interface Pace {
  /** One image, ms. */
  frameMs: number;
  /** What comes on top once, ms: getting ready. */
  startMs: number;
}

export const middleOf = (values: readonly number[]): number => {
  const v = [...values].sort((a, b) => a - b);
  const k = v.length >> 1;
  return v.length % 2 === 1 ? (v[k] ?? 0) : ((v[k - 1] ?? 0) + (v[k] ?? 0)) / 2;
};

/** The middle time of the later images of each run: one that something else held up does not count. */
function runsOf(begun: readonly number[]): number[] {
  const images = begun.length - 1;
  const out: number[] = [];
  for (let first = 0; first + WARM + FEW <= images; first += RUN) {
    const later: number[] = [];
    for (let i = first + WARM; i < Math.min(images, first + RUN); i++)
      later.push((begun[i + 1] ?? 0) - (begun[i] ?? 0));
    out.push(middleOf(later));
  }
  return out;
}

/**
 * What the images take whose work began at `begun` (ms since the video was asked for; the last number: when all
 * of them were done), in runs of `RUN`, the first at the begin of the video. `null`: too few that did not wait
 * for the card.
 */
export function paceOf(begun: readonly number[]): Pace | null {
  const runs = runsOf(begun);
  const [own] = runs;
  if (own === undefined) return null;
  const frameMs = runs.reduce((a, b) => a + b, 0) / runs.length;
  const first = Math.min(RUN, begun.length - 1);
  return { frameMs, startMs: Math.max(0, (begun[first] ?? 0) - first * own) };
}

/** Whether more images would tell nothing new, as two places of the video take the same, or take too long. */
export function isEnough(begun: readonly number[]): boolean {
  const images = begun.length - 1;
  const runs = runsOf(begun);
  if (runs.length === 0) return false;
  if ((begun[images] ?? 0) - (begun[WARM] ?? 0) > LONG) return true;
  const [a, b] = runs.slice(-2);
  return (
    images % RUN === 0 && a !== undefined && b !== undefined && Math.abs(a - b) <= STEADY * Math.max(a, b)
  );
}
