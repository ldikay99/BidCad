// The light of an image of a film and the way of its camera, from the numbers of `view3d.film`.
import { FILM_NUMBERS } from "./messages.ts";

/** The place of the azimuth in the numbers of an image. */
const AZIMUTH = 3;
/** The place of the number that says whether a shot begins. */
export const CUT = 13;

/**
 * Exposure (stops), sun (altitude and azimuth), whether a shot begins, whether a door or anything else moved, and whether all
 * of a model that was being built stands from here on, of image `i`.
 */
export function lightAt(poses: Float64Array, i: number) {
  const [stops = 0, altitude = 0, azimuth = 0, cut = 0, opens = 0] = poses.subarray(
    i * FILM_NUMBERS + 10,
    (i + 1) * FILM_NUMBERS,
  );
  return { stops, altitude, azimuth, cut: cut > 0.5, opens: opens > 0.5, built: opens > 1.5 };
}

/**
 * Where the camera of image `i` is when its shutter closes, open for a `share` of the time until the next image;
 * null: it stands still. The next image tells the way; the last one where a shot ends, whose way is not that to
 * the next shot.
 */
export function shutterAt(poses: Float64Array, i: number, share: number): Float64Array | null {
  const at = (k: number) => poses.subarray(k * FILM_NUMBERS, (k + 1) * FILM_NUMBERS);
  const count = Math.floor(poses.length / FILM_NUMBERS);
  const next = i + 1 < count && !lightAt(poses, i + 1).cut;
  if (!next && (i === 0 || lightAt(poses, i).cut)) return null;
  const [a, b] = next ? [at(i), at(i + 1)] : [at(i - 1), at(i)];
  const k = Math.max(0, Math.min(1, share)) / 2;
  const now = at(i);
  const then = now.map((v, n) => {
    let d = (b[n] ?? 0) - (a[n] ?? 0);
    // The shorter way round.
    if (n === AZIMUTH) d -= Math.round(d / (2 * Math.PI)) * 2 * Math.PI;
    return v + d * k;
  });
  const moves = then.subarray(0, 8).some((v, n) => Math.abs(v - (now[n] ?? 0)) > 1e-7);
  return moves && k > 0 ? then : null;
}
