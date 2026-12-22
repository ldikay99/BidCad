import type { Point } from "@bidcad/engine-client";
import type { FrameScheduler } from "./forwarder.ts";
import { LASSO_HOLD_MS } from "./gesture.ts";

/** Pixels a finger may wander and still tap or hold (fingers are less steady than a mouse). */
export const TOUCH_SLOP = 8;
/** A finger held still this long (ms) is a long press: the shortcut menu, as the secondary button. */
export const LONG_PRESS_MS = 500;
/**
 * A finger that moved stays undecided this long (ms) after it touched, so a second finger landing a
 * moment later still turns the touch into a pinch instead of a selection window.
 */
export const TOUCH_SETTLE_MS = 80;
/** Fingers closer than this (px) give no usable pinch distance. */
const MIN_SPREAD = 1;
/** Most a single pinch step zooms either way (a finger landing on top of another is not a zoom). */
const MAX_STEP_FACTOR = 8;

/** One finger's position (CSS pixels from the canvas corner; client pixels for menus) at a time (ms). */
export interface TouchSample {
  readonly id: number;
  readonly x: number;
  readonly y: number;
  readonly clientX: number;
  readonly clientY: number;
  readonly t: number;
}

/** A pinch step between two frames: zoom about the old midpoint by `factor`, and move it to `to`. */
export interface PinchStep {
  readonly factor: number;
  readonly from: Point;
  readonly to: Point;
}

/** What the canvas does for the touch gesture. */
export interface TouchSink {
  /**
   * One finger pressed (at `press`, with the time it rested before moving): replayed as a primary-button
   * press, as a mouse would have sent it.
   */
  press(press: TouchSample, held: boolean): void;
  /** The pressing finger moved (after `press`). */
  drag(at: TouchSample): void;
  /** The pressing finger lifted (after `press`). */
  release(at: TouchSample): void;
  /** The pressing finger was taken by the system (after `press`). */
  abort(at: TouchSample): void;
  /** Two fingers moved: one frame of pinch zoom and pan. */
  pinch(step: PinchStep): void;
  /** A finger held still: the secondary button's job (shortcut menu, or Enter during a command). */
  longPress(at: TouchSample): void;
}

export interface TouchTimers {
  set(callback: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

const realTimers: TouchTimers = {
  set: (callback, ms) => setTimeout(callback, ms),
  clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

const animationFrames: FrameScheduler = {
  request: (callback) => requestAnimationFrame(callback),
  cancel: (handle) => cancelAnimationFrame(handle),
};

type State =
  | { kind: "idle" }
  /** One finger down, nothing sent yet: a tap, a drag, a long press or the start of a pinch. */
  | { kind: "pending"; press: TouchSample; last: TouchSample; moved: boolean; timer: unknown }
  /** One finger pressing like a mouse button (its press was replayed). */
  | { kind: "pressing"; id: number }
  /** Two fingers: pinch zoom and pan. `sent` is where the last step left the fingers. */
  | { kind: "pinch"; a: TouchSample; b: TouchSample; sent: { mid: Point; spread: number } }
  /** The gesture is over (a long press, or a pinch that lost a finger): wait until every finger lifts. */
  | { kind: "done" };

function mid(a: TouchSample, b: TouchSample): Point {
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}

function spread(a: TouchSample, b: TouchSample): number {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

/**
 * The fingers on the canvas. One finger behaves like the primary mouse button, but its press is held
 * back until the finger moves (a drag: selection window, lasso, grip drag) or lifts (a tap: a click),
 * so a second finger arriving first turns the touch into a pinch and no point is placed; a finger held
 * still is a long press. Two fingers zoom about their midpoint and pan with it, one step per animation
 * frame. Fingers beyond the second, and fingers that land once a one-finger drag is under way, are
 * ignored. Pure input routing: the canvas turns the sink's calls into engine input.
 */
export class TouchGestures {
  readonly #sink: TouchSink;
  readonly #timers: TouchTimers;
  readonly #frames: FrameScheduler;
  #state: State = { kind: "idle" };
  /** Every finger down on the canvas (pressing, pinching or ignored). */
  readonly #down = new Set<number>();
  #frame: number | null = null;

  constructor(sink: TouchSink, timers: TouchTimers = realTimers, frames: FrameScheduler = animationFrames) {
    this.#sink = sink;
    this.#timers = timers;
    this.#frames = frames;
  }

  /** What the gesture is doing (for tests and the canvas). */
  get state(): State["kind"] {
    return this.#state.kind;
  }

  down(at: TouchSample): void {
    this.#down.add(at.id);
    const s = this.#state;
    switch (s.kind) {
      case "idle": {
        const timer = this.#timers.set(() => this.#longPress(), LONG_PRESS_MS);
        this.#state = { kind: "pending", press: at, last: at, moved: false, timer };
        return;
      }
      case "pending":
        // A second finger before anything was sent: a pinch, and the first finger's press never happens.
        this.#timers.clear(s.timer);
        this.#state = {
          kind: "pinch",
          a: s.last,
          b: at,
          sent: { mid: mid(s.last, at), spread: spread(s.last, at) },
        };
        return;
      default:
        // A one-finger drag keeps going; a third finger, or one after a long press, does nothing.
        return;
    }
  }

  move(at: TouchSample): void {
    const s = this.#state;
    switch (s.kind) {
      case "pending": {
        if (at.id !== s.press.id) return;
        if (s.moved) {
          this.#state = { ...s, last: at };
          if (at.t - s.press.t >= TOUCH_SETTLE_MS) this.#commit(at);
          return;
        }
        if (Math.hypot(at.x - s.press.x, at.y - s.press.y) <= TOUCH_SLOP) {
          this.#state = { ...s, last: at };
          return;
        }
        // It moved: no long press. A drag once the touch has settled (a second finger may still come).
        this.#timers.clear(s.timer);
        const wait = TOUCH_SETTLE_MS - (at.t - s.press.t);
        if (wait <= 0) {
          this.#state = { ...s, last: at, moved: true };
          this.#commit(at);
          return;
        }
        const timer = this.#timers.set(() => {
          const now = this.#state;
          if (now.kind === "pending") this.#commit(now.last);
        }, wait);
        this.#state = { ...s, last: at, moved: true, timer };
        return;
      }
      case "pressing":
        if (at.id === s.id) this.#sink.drag(at);
        return;
      case "pinch":
        if (at.id === s.a.id) this.#state = { ...s, a: at };
        else if (at.id === s.b.id) this.#state = { ...s, b: at };
        else return;
        this.#schedule();
        return;
      default:
        return;
    }
  }

  up(at: TouchSample): void {
    this.#down.delete(at.id);
    const s = this.#state;
    switch (s.kind) {
      case "pending":
        if (at.id !== s.press.id) break;
        this.#timers.clear(s.timer);
        if (s.moved) {
          // A quick flick: a drag from the press to here.
          this.#commit(s.last);
          this.#sink.release(at);
        } else {
          // A tap: a click where the finger touched.
          this.#sink.press(s.press, false);
          this.#sink.release({ ...s.press, t: at.t });
        }
        this.#state = { kind: "done" };
        break;
      case "pressing":
        if (at.id !== s.id) break;
        this.#sink.release(at);
        this.#state = { kind: "done" };
        break;
      case "pinch":
        if (at.id !== s.a.id && at.id !== s.b.id) break;
        this.#flush();
        this.#state = { kind: "done" };
        break;
      default:
        break;
    }
    if (this.#down.size === 0) this.#state = { kind: "idle" };
  }

  /** The system took a finger (`pointercancel`): forget it without a click. */
  cancel(at: TouchSample): void {
    this.#down.delete(at.id);
    const s = this.#state;
    if (s.kind === "pending" && at.id === s.press.id) {
      this.#timers.clear(s.timer);
      this.#state = { kind: "done" };
    } else if (s.kind === "pressing" && at.id === s.id) {
      this.#sink.abort(at);
      this.#state = { kind: "done" };
    } else if (s.kind === "pinch" && (at.id === s.a.id || at.id === s.b.id)) {
      this.#flush();
      this.#state = { kind: "done" };
    }
    if (this.#down.size === 0) this.#state = { kind: "idle" };
  }

  /**
   * Forget every finger: the canvas is going away, or a new touch sequence began (its first finger is
   * the primary pointer), so any finger whose release was lost cannot block the new gesture.
   */
  reset(): void {
    const s = this.#state;
    if (s.kind === "pending") this.#timers.clear(s.timer);
    if (this.#frame !== null) this.#frames.cancel(this.#frame);
    this.#frame = null;
    this.#down.clear();
    this.#state = { kind: "idle" };
  }

  #commit(at: TouchSample): void {
    const s = this.#state;
    if (s.kind !== "pending") return;
    this.#state = { kind: "pressing", id: s.press.id };
    // Resting before the drag makes a lasso, as with a mouse.
    this.#sink.press(s.press, at.t - s.press.t >= LASSO_HOLD_MS);
    this.#sink.drag(at);
  }

  #longPress(): void {
    const s = this.#state;
    if (s.kind !== "pending" || s.moved) return;
    this.#state = { kind: "done" };
    this.#sink.longPress(s.press);
  }

  #schedule(): void {
    if (this.#frame === null) this.#frame = this.#frames.request(() => this.#flush());
  }

  /** Sends the pinch step since the last one (once per frame, and when a finger lifts). */
  #flush(): void {
    if (this.#frame !== null) this.#frames.cancel(this.#frame);
    this.#frame = null;
    const s = this.#state;
    if (s.kind !== "pinch") return;
    const now = { mid: mid(s.a, s.b), spread: spread(s.a, s.b) };
    const step = pinchStep(s.sent, now);
    if (step === null) return;
    this.#state = { ...s, sent: now };
    this.#sink.pinch(step);
  }
}

/** The pinch step from one pair of finger positions to the next, or null when nothing changed. */
export function pinchStep(
  from: { mid: Point; spread: number },
  to: { mid: Point; spread: number },
): PinchStep | null {
  const usable = from.spread >= MIN_SPREAD && to.spread >= MIN_SPREAD;
  const raw = usable ? to.spread / from.spread : 1;
  const factor = Number.isFinite(raw) ? Math.min(MAX_STEP_FACTOR, Math.max(1 / MAX_STEP_FACTOR, raw)) : 1;
  if (factor === 1 && from.mid.x === to.mid.x && from.mid.y === to.mid.y) return null;
  return { factor, from: from.mid, to: to.mid };
}

/** A view change in engine terms: zoom about the canvas centre by `factor`, then pan by `dx`, `dy` (px). */
export interface ViewNudge {
  readonly factor: number;
  readonly dx: number;
  readonly dy: number;
}

/**
 * The pinch step as a zoom about the canvas centre and a pan: the drawing point under the old midpoint
 * ends under the new one. Zooming about the centre by f moves a point at offset o from it to o·f, so the
 * pan is (to − from) + o·(1 − f). `plan`: the part of the canvas the plan is on.
 */
export function nudgeOf(
  step: PinchStep,
  plan: { x?: number; y?: number; width: number; height: number },
): ViewNudge {
  const ox = step.from.x - (plan.x ?? 0) - plan.width / 2;
  const oy = step.from.y - (plan.y ?? 0) - plan.height / 2;
  return {
    factor: step.factor,
    dx: step.to.x - step.from.x + ox * (1 - step.factor),
    dy: step.to.y - step.from.y + oy * (1 - step.factor),
  };
}

/** `a` then `b` as one nudge: zooming by b.factor scales a's pan too. */
export function composeNudges(a: ViewNudge, b: ViewNudge): ViewNudge {
  return { factor: a.factor * b.factor, dx: a.dx * b.factor + b.dx, dy: a.dy * b.factor + b.dy };
}

/**
 * Sends view nudges to the engine one at a time: while one is being answered, the next ones are
 * folded into a single nudge, so a slow engine is never flooded and no motion is lost.
 */
export class NudgeSender {
  readonly #send: (nudge: ViewNudge) => Promise<unknown>;
  #pending: ViewNudge | null = null;
  #busy = false;
  #disposed = false;

  constructor(send: (nudge: ViewNudge) => Promise<unknown>) {
    this.#send = send;
  }

  push(nudge: ViewNudge): void {
    if (this.#disposed) return;
    this.#pending = this.#pending === null ? nudge : composeNudges(this.#pending, nudge);
    this.#next();
  }

  dispose(): void {
    this.#disposed = true;
    this.#pending = null;
  }

  #next(): void {
    const nudge = this.#pending;
    if (this.#busy || nudge === null || this.#disposed) return;
    this.#pending = null;
    this.#busy = true;
    this.#send(nudge)
      .catch(() => undefined)
      .finally(() => {
        this.#busy = false;
        this.#next();
      });
  }
}

/** What the canvas does with the fingers when the engine reads them itself (the 3D view). */
export interface RawTouchSink {
  send(kind: "down" | "move" | "up" | "leave", at: TouchSample): void;
  /** A finger held still: the secondary button's job, as in the drawing. */
  longPress(at: TouchSample): void;
}

/**
 * Fingers in the 3D view: every one is forwarded as it is (the engine turns with one, pans and pinches
 * with two, clicks on a tap). Only the long press is kept here: that finger is taken back from the
 * engine with `leave`, which never clicks.
 */
export class RawTouches {
  readonly #sink: RawTouchSink;
  readonly #timers: TouchTimers;
  readonly #fingers = new Map<number, TouchSample>();
  #held: { id: number; timer: unknown } | null = null;

  constructor(sink: RawTouchSink, timers: TouchTimers = realTimers) {
    this.#sink = sink;
    this.#timers = timers;
  }

  /** The finger is one this class follows. */
  has(id: number): boolean {
    return this.#fingers.has(id);
  }

  down(at: TouchSample): void {
    this.#stopHold();
    this.#fingers.set(at.id, at);
    this.#sink.send("down", at);
    if (this.#fingers.size !== 1) return;
    const timer = this.#timers.set(() => {
      this.#held = null;
      this.#fingers.delete(at.id);
      this.#sink.send("leave", at);
      this.#sink.longPress(at);
    }, LONG_PRESS_MS);
    this.#held = { id: at.id, timer };
  }

  move(at: TouchSample): void {
    const start = this.#fingers.get(at.id);
    if (start === undefined) return;
    if (this.#held?.id === at.id) {
      // Small wandering keeps the hold and is not sent, so a tap stays where it was.
      if (Math.hypot(at.x - start.x, at.y - start.y) <= TOUCH_SLOP) return;
      this.#stopHold();
    }
    this.#sink.send("move", at);
  }

  up(at: TouchSample): void {
    this.#lift("up", at);
  }

  cancel(at: TouchSample): void {
    this.#lift("leave", at);
  }

  reset(): void {
    this.#stopHold();
    for (const at of this.#fingers.values()) this.#sink.send("leave", at);
    this.#fingers.clear();
  }

  #lift(kind: "up" | "leave", at: TouchSample): void {
    if (!this.#fingers.delete(at.id)) return;
    if (this.#held?.id === at.id) this.#stopHold();
    this.#sink.send(kind, at);
  }

  #stopHold(): void {
    if (this.#held !== null) this.#timers.clear(this.#held.timer);
    this.#held = null;
  }
}
