/** The parts of a `wheel` event that tell a mouse from a trackpad. */
export interface WheelLike {
  readonly deltaMode: number;
  readonly deltaX: number;
  readonly deltaY: number;
  readonly ctrlKey: boolean;
  readonly shiftKey: boolean;
  readonly timeStamp: number;
  /** Not standard, but in every browser except Firefox. */
  readonly wheelDeltaX?: number;
  readonly wheelDeltaY?: number;
}

/** Events closer than this (ms) belong to one gesture: they come from the same device. */
export const GESTURE_GAP_MS = 250;
/** A wheel moves at least this many pixels per notch; fingers start slower. */
const NOTCH_PX = 50;

/**
 * What one event looks like: `true` a wheel, `false` fingers, `null` it could be either.
 * - lines or pages instead of pixels: a wheel (Firefox);
 * - sideways and down at once, fractions of a pixel, or a few pixels: fingers;
 * - legacy deltas in whole notches of 120: a wheel. On a Mac fingers report three times the pixels moved,
 *   which can be 120 by chance, so that relation counts for fingers.
 */
function looksLikeWheel(e: WheelLike): boolean | null {
  if (e.deltaMode !== 0) return true;
  const { deltaX, deltaY } = e;
  if (deltaX !== 0 && deltaY !== 0) return false;
  // With Shift some browsers turn a wheel sideways; alone, only fingers go sideways.
  if (deltaX !== 0 && !e.shiftKey) return false;
  const delta = Math.abs(deltaY === 0 ? deltaX : deltaY);
  if (delta === 0) return null;
  const legacy = Math.abs((deltaY === 0 ? e.wheelDeltaX : e.wheelDeltaY) ?? 0);
  if (legacy !== 0) {
    if (Number.isInteger(delta) && legacy === delta * 3 && delta < NOTCH_PX) return false;
    if (legacy % 120 === 0) return true;
    return false;
  }
  return Number.isInteger(delta) && delta >= NOTCH_PX ? true : delta < NOTCH_PX ? false : null;
}

/**
 * Tells two fingers on a trackpad from the wheel of a mouse, as far as browsers let a page know: the
 * first clear event of a gesture decides for all of it, so a fast swipe does not turn into a zoom half
 * way. Unclear ones count as what was used last (a wheel at first).
 */
export class WheelKind {
  #trackpad = false;
  #sure = false;
  #last = Number.NEGATIVE_INFINITY;

  /** Whether the event comes from fingers on a trackpad. */
  trackpad(e: WheelLike): boolean {
    if (e.timeStamp - this.#last > GESTURE_GAP_MS) this.#sure = false;
    this.#last = e.timeStamp;
    if (!this.#sure) {
      const wheel = looksLikeWheel(e);
      if (wheel !== null) {
        this.#trackpad = !wheel;
        this.#sure = true;
      }
    }
    return this.#trackpad;
  }
}
